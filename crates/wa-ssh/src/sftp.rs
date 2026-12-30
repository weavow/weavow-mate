//! SFTP 远端文件浏览、文件系统变更、小文本快捷编辑与分块队列传输引擎。
//!
//! 安全基线：
//! - 下载写入 `<target>.weavow.part`，完整结束后原子重命名，失败/取消清理临时文件；
//! - 快捷文本编辑强制 2 MiB 大小上限，防止误点超大日志撑爆内存；
//! - 传输任务受全局并发信号量限流，支持实时暂停（PAUSE）、恢复（RESUME）与取消（CANCEL）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::RwLock;
use russh::client::Handle;
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::FileAttributes;
use tokio::fs::{self, File as TokioFile};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{watch, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use wa_core::{new_id, AppError, AppResult, EnvironmentTag, ErrorCode, TransferState};

use crate::client::SshClientHandler;
use crate::model::{
    SftpDirListing, SftpEntry, SftpFsMutation, SftpTextFile, TransferControlAction,
    TransferDirection, TransferProgress, TransferProgressSink,
};

/// 远端小文本快捷阅读/编辑上限（2 MiB）。
pub const MAX_QUICK_EDIT_BYTES: usize = 2 * 1024 * 1024;

/// 分块流式传输块大小（128 KiB）。
const TRANSFER_CHUNK_BYTES: usize = 128 * 1024;

/// 进度推送节流间隔（120ms）。
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(120);

/// 已建立的 SFTP 子系统会话封装。
pub struct ActiveSftpSession {
    /// SFTP 会话 ID。
    pub id: String,
    /// 关联的连接 ID。
    pub connection_id: String,
    /// 连接展示名。
    pub connection_name: String,
    /// 来源 SSH 会话 ID（若为联动打开）。
    pub linked_ssh_session_id: Option<String>,
    /// 环境标签。
    pub environment_tag: EnvironmentTag,
    /// 底层 SFTP 协议会话。
    pub sftp: Arc<SftpSession>,
    /// 保持底层 SSH 连接存活（独立 SFTP 拥有句柄；联动 SFTP 共享 Arc）。
    pub _ssh_handle: Arc<Handle<SshClientHandler>>,
}

impl ActiveSftpSession {
    /// 在已认证 SSH 句柄上启动 SFTP 子系统并返回规范化主目录。
    pub async fn open_on_handle(
        connection_id: String,
        connection_name: String,
        linked_ssh_session_id: Option<String>,
        environment_tag: EnvironmentTag,
        ssh_handle: Arc<Handle<SshClientHandler>>,
    ) -> AppResult<(Self, String)> {
        let channel = ssh_handle.channel_open_session().await.map_err(|err| {
            AppError::new(
                ErrorCode::WaSftpRemoteError,
                format!("打开 SFTP SSH 通道失败：{err}"),
            )
        })?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSftpRemoteError,
                    format!("请求远端 SFTP 子系统失败：{err}"),
                )
            })?;

        let sftp = SftpSession::new(channel.into_stream())
            .await
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaSftpRemoteError,
                    format!("初始化 SFTP 会话失败：{err}"),
                )
            })?;

        let home_dir = sftp
            .canonicalize(".")
            .await
            .unwrap_or_else(|_| "/".to_string());

        let session = Self {
            id: format!("sftp_{}", new_id()),
            connection_id,
            connection_name,
            linked_ssh_session_id,
            environment_tag,
            sftp: Arc::new(sftp),
            _ssh_handle: ssh_handle,
        };
        Ok((session, home_dir))
    }

    /// 列出远端目录内容（目录优先，按名称不区分大小写排序）。
    pub async fn list_dir(&self, remote_path: &str) -> AppResult<SftpDirListing> {
        let trimmed = remote_path.trim();
        let query_path = if trimmed.is_empty() || trimmed == "~" {
            ".".to_string()
        } else {
            trimmed.to_string()
        };

        let canonical = self
            .sftp
            .canonicalize(&query_path)
            .await
            .unwrap_or_else(|_| query_path.clone());

        let read_dir = self.sftp.read_dir(&canonical).await.map_err(|err| {
            AppError::new(
                ErrorCode::WaSftpRemoteError,
                format!("读取远端目录失败（{canonical}）：{err}"),
            )
        })?;

        let mut entries = Vec::new();
        for item in read_dir {
            let name = item.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let meta = item.metadata();
            let full_path = join_posix_path(&canonical, &name);
            let is_symlink = meta.is_symlink();
            let mut is_dir = meta.is_dir();
            let symlink_target = if is_symlink {
                let target = self.sftp.read_link(&full_path).await.ok();
                if let Ok(target_meta) = self.sftp.metadata(&full_path).await {
                    is_dir = target_meta.is_dir();
                }
                target
            } else {
                None
            };

            let perms = meta.permissions.unwrap_or(0) & 0o7777;
            let modified_ms = meta.mtime.map(|sec| i64::from(sec) * 1000);

            entries.push(SftpEntry {
                name,
                path: full_path,
                is_dir,
                is_symlink,
                size: meta.size.unwrap_or(0),
                permissions: perms,
                permissions_octal: format!("{perms:04o}"),
                modified_ms,
                symlink_target,
            });
        }

        entries.sort_by(|a, b| {
            b.is_dir.cmp(&a.is_dir).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });

        Ok(SftpDirListing {
            current_path: canonical,
            entries,
        })
    }

    /// 执行远端文件系统变更（新建目录 / 重命名 / 删除 / 修改权限）。
    pub async fn mutate(&self, mutation: SftpFsMutation) -> AppResult<()> {
        match mutation {
            SftpFsMutation::Mkdir { path } => self
                .sftp
                .create_dir(&path)
                .await
                .map_err(|err| sftp_err("创建远端目录失败", &path, err)),
            SftpFsMutation::Rename { old_path, new_path } => self
                .sftp
                .rename(&old_path, &new_path)
                .await
                .map_err(|err| sftp_err("重命名远端文件失败", &old_path, err)),
            SftpFsMutation::Delete { path, is_dir } => {
                if is_dir {
                    self.sftp
                        .remove_dir(&path)
                        .await
                        .map_err(|err| sftp_err("删除远端目录失败（请先清空目录）", &path, err))
                } else {
                    self.sftp
                        .remove_file(&path)
                        .await
                        .map_err(|err| sftp_err("删除远端文件失败", &path, err))
                }
            }
            SftpFsMutation::Chmod { path, mode } => {
                let attrs = FileAttributes {
                    permissions: Some(mode & 0o7777),
                    ..Default::default()
                };
                self.sftp
                    .set_metadata(&path, attrs)
                    .await
                    .map_err(|err| sftp_err("修改远端文件权限失败", &path, err))
            }
        }
    }

    /// 快捷读取远端小文本文件（受 2 MiB 硬限制保护）。
    pub async fn read_text_file(&self, remote_path: &str) -> AppResult<SftpTextFile> {
        let meta = self
            .sftp
            .metadata(remote_path)
            .await
            .map_err(|err| sftp_err("读取远端文件属性失败", remote_path, err))?;
        if meta.is_dir() {
            return Err(AppError::validation("不能将目录作为文本文件打开"));
        }
        let size = meta.size.unwrap_or(0) as usize;
        if size > MAX_QUICK_EDIT_BYTES {
            return Err(AppError::validation(format!(
                "远端文件体积（{:.2} MiB）超过内置快捷编辑上限（2 MiB），请下载到本地查看",
                size as f64 / (1024.0 * 1024.0)
            )));
        }

        let bytes = self
            .sftp
            .read(remote_path)
            .await
            .map_err(|err| sftp_err("读取远端文本内容失败", remote_path, err))?;
        let content = String::from_utf8(bytes).map_err(|_| {
            AppError::validation("该远端文件包含非 UTF-8 二进制字节，无法以文本模式快捷编辑")
        })?;

        Ok(SftpTextFile {
            path: remote_path.to_string(),
            size_bytes: content.len(),
            content,
            encoding: "UTF-8".to_string(),
        })
    }

    /// 将快捷编辑后的 UTF-8 文本写回远端文件。
    pub async fn write_text_file(&self, remote_path: &str, content: &str) -> AppResult<()> {
        if content.len() > MAX_QUICK_EDIT_BYTES {
            return Err(AppError::validation("写入内容超过 2 MiB 快捷编辑上限"));
        }
        self.sftp
            .write(remote_path, content.as_bytes())
            .await
            .map_err(|err| sftp_err("保存远端文本文件失败", remote_path, err))
    }

    /// 关闭底层 SFTP 子系统。
    pub async fn close(&self) {
        let _ = self.sftp.close().await;
    }
}

struct TransferControlHandle {
    pause_tx: watch::Sender<bool>,
    cancel: CancellationToken,
}

/// 全局 SFTP 分块传输队列与并发限流管理器。
pub struct TransferManager {
    semaphore: Arc<Semaphore>,
    tasks: Arc<RwLock<HashMap<String, TransferControlHandle>>>,
}

impl TransferManager {
    /// 创建带并发上限（默认 3）的传输管理器。
    pub fn new(max_concurrent: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(max_concurrent.clamp(1, 8))),
            tasks: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// 启动异步分块上传或下载任务，返回任务 ID，实时进度推送至 `sink`。
    pub fn start_transfer(
        &self,
        sftp: Arc<SftpSession>,
        direction: TransferDirection,
        local_path: PathBuf,
        remote_path: String,
        sink: Arc<dyn TransferProgressSink>,
        parent_cancel: CancellationToken,
    ) -> AppResult<String> {
        if remote_path.trim().is_empty() {
            return Err(AppError::validation("远端文件路径不能为空"));
        }
        validate_local_target_path(&local_path)?;

        let task_id = format!("xfer_{}", new_id());
        let cancel = parent_cancel.child_token();
        let (pause_tx, pause_rx) = watch::channel(false);

        self.tasks.write().insert(
            task_id.clone(),
            TransferControlHandle {
                pause_tx,
                cancel: cancel.clone(),
            },
        );

        let local_str = local_path.display().to_string();
        sink.send(TransferProgress {
            task_id: task_id.clone(),
            direction,
            local_path: local_str.clone(),
            remote_path: remote_path.clone(),
            state: TransferState::Queued,
            bytes_transferred: 0,
            total_bytes: 0,
            speed_bytes_per_sec: 0,
            error_message: None,
        });

        let sem = Arc::clone(&self.semaphore);
        let tasks_map = Arc::clone(&self.tasks);
        let tid = task_id.clone();

        tokio::spawn(async move {
            let permit = tokio::select! {
                _ = cancel.cancelled() => {
                    emit_terminal(&sink, &tid, direction, &local_str, &remote_path, TransferState::Canceled, 0, 0, None);
                    tasks_map.write().remove(&tid);
                    return;
                }
                p = sem.acquire_owned() => match p {
                    Ok(permit) => permit,
                    Err(_) => {
                        tasks_map.write().remove(&tid);
                        return;
                    }
                }
            };

            let res = match direction {
                TransferDirection::Download => {
                    run_download(
                        &tid,
                        sftp,
                        &local_path,
                        &remote_path,
                        &sink,
                        pause_rx,
                        &cancel,
                    )
                    .await
                }
                TransferDirection::Upload => {
                    run_upload(
                        &tid,
                        sftp,
                        &local_path,
                        &remote_path,
                        &sink,
                        pause_rx,
                        &cancel,
                    )
                    .await
                }
            };

            drop(permit);
            tasks_map.write().remove(&tid);

            if let Err(err) = res {
                let state = if err.code == ErrorCode::WaOperationCanceled {
                    TransferState::Canceled
                } else {
                    TransferState::Failed
                };
                emit_terminal(
                    &sink,
                    &tid,
                    direction,
                    &local_str,
                    &remote_path,
                    state,
                    0,
                    0,
                    if state == TransferState::Failed {
                        Some(err.message)
                    } else {
                        None
                    },
                );
            }
        });

        Ok(task_id)
    }

    /// 暂停、继续或取消运行中的 SFTP 传输任务。
    pub fn control_task(&self, task_id: &str, action: TransferControlAction) -> AppResult<()> {
        let guard = self.tasks.read();
        let Some(handle) = guard.get(task_id) else {
            return Err(AppError::not_found("未找到该活跃传输任务（可能已完成）"));
        };
        match action {
            TransferControlAction::Pause => {
                let _ = handle.pause_tx.send(true);
            }
            TransferControlAction::Resume => {
                let _ = handle.pause_tx.send(false);
            }
            TransferControlAction::Cancel => {
                handle.cancel.cancel();
            }
        }
        Ok(())
    }

    /// 取消全部活跃传输任务（供退出清理调用）。
    pub fn cancel_all(&self) {
        for handle in self.tasks.read().values() {
            handle.cancel.cancel();
        }
        self.tasks.write().clear();
    }

    /// 当前活跃传输任务数量。
    pub fn active_count(&self) -> usize {
        self.tasks.read().len()
    }
}

async fn run_download(
    task_id: &str,
    sftp: Arc<SftpSession>,
    local_path: &Path,
    remote_path: &str,
    sink: &Arc<dyn TransferProgressSink>,
    mut pause_rx: watch::Receiver<bool>,
    cancel: &CancellationToken,
) -> AppResult<()> {
    let local_str = local_path.display().to_string();
    let meta = sftp
        .metadata(remote_path)
        .await
        .map_err(|err| sftp_err("获取远端文件大小失败", remote_path, err))?;
    let total_bytes = meta.size.unwrap_or(0);

    if let Some(parent) = local_path.parent() {
        fs::create_dir_all(parent).await.map_err(|err| {
            AppError::new(
                ErrorCode::WaFsIoError,
                format!("创建本地下载目录失败：{err}"),
            )
        })?;
    }

    // 先写入同目录 `.weavow.part` 临时文件，完整下载后再原子重命名。
    let part_path = PathBuf::from(format!("{local_str}.weavow.part"));
    let mut remote_file = sftp
        .open(remote_path)
        .await
        .map_err(|err| sftp_err("打开远端文件失败", remote_path, err))?;
    let mut local_file = TokioFile::create(&part_path).await.map_err(|err| {
        AppError::new(
            ErrorCode::WaFsIoError,
            format!("创建本地临时文件失败：{err}"),
        )
    })?;

    let mut buf = vec![0u8; TRANSFER_CHUNK_BYTES];
    let mut transferred = 0u64;
    let started_at = Instant::now();
    let mut last_emit = Instant::now();

    let copy_res: AppResult<()> = async {
        loop {
            wait_if_paused(
                &mut pause_rx,
                cancel,
                sink,
                task_id,
                TransferDirection::Download,
                &local_str,
                remote_path,
                transferred,
                total_bytes,
            )
            .await?;

            let read_n = tokio::select! {
                _ = cancel.cancelled() => {
                    return Err(AppError::new(ErrorCode::WaOperationCanceled, "下载已取消"));
                }
                res = remote_file.read(&mut buf) => {
                    res.map_err(|err| AppError::new(ErrorCode::WaSftpRemoteError, format!("读取远端数据块失败：{err}")))?
                }
            };
            if read_n == 0 {
                break;
            }
            local_file
                .write_all(&buf[..read_n])
                .await
                .map_err(|err| AppError::new(ErrorCode::WaFsIoError, format!("写入本地文件失败：{err}")))?;
            transferred += read_n as u64;

            if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                emit_progress(
                    sink,
                    task_id,
                    TransferDirection::Download,
                    &local_str,
                    remote_path,
                    TransferState::Running,
                    transferred,
                    total_bytes,
                    started_at,
                );
                last_emit = Instant::now();
            }
        }
        local_file
            .flush()
            .await
            .map_err(|err| AppError::new(ErrorCode::WaFsIoError, format!("刷新本地文件失败：{err}")))?;
        Ok(())
    }
    .await;

    drop(local_file);
    let _ = remote_file.close().await;

    if let Err(err) = copy_res {
        let _ = fs::remove_file(&part_path).await;
        return Err(err);
    }

    fs::rename(&part_path, local_path).await.map_err(|err| {
        warn!(module = "sftp", error = %err, "原子重命名临时下载文件失败");
        AppError::new(
            ErrorCode::WaFsIoError,
            format!("保存最终下载文件失败：{err}"),
        )
    })?;

    info!(
        module = "sftp",
        task_id = %task_id,
        bytes = transferred,
        "SFTP 文件下载完成"
    );
    emit_terminal(
        sink,
        task_id,
        TransferDirection::Download,
        &local_str,
        remote_path,
        TransferState::Completed,
        transferred,
        total_bytes.max(transferred),
        None,
    );
    Ok(())
}

async fn run_upload(
    task_id: &str,
    sftp: Arc<SftpSession>,
    local_path: &Path,
    remote_path: &str,
    sink: &Arc<dyn TransferProgressSink>,
    mut pause_rx: watch::Receiver<bool>,
    cancel: &CancellationToken,
) -> AppResult<()> {
    let local_str = local_path.display().to_string();
    let local_meta = fs::metadata(local_path).await.map_err(|err| {
        AppError::new(
            ErrorCode::WaFsIoError,
            format!("读取本地文件信息失败：{err}"),
        )
    })?;
    let total_bytes = local_meta.len();

    let mut local_file = TokioFile::open(local_path)
        .await
        .map_err(|err| AppError::new(ErrorCode::WaFsIoError, format!("打开本地文件失败：{err}")))?;
    let mut remote_file = sftp
        .create(remote_path)
        .await
        .map_err(|err| sftp_err("创建远端目标文件失败", remote_path, err))?;

    let mut buf = vec![0u8; TRANSFER_CHUNK_BYTES];
    let mut transferred = 0u64;
    let started_at = Instant::now();
    let mut last_emit = Instant::now();

    let upload_res: AppResult<()> = async {
        loop {
            wait_if_paused(
                &mut pause_rx,
                cancel,
                sink,
                task_id,
                TransferDirection::Upload,
                &local_str,
                remote_path,
                transferred,
                total_bytes,
            )
            .await?;

            let read_n = tokio::select! {
                _ = cancel.cancelled() => {
                    return Err(AppError::new(ErrorCode::WaOperationCanceled, "上传已取消"));
                }
                res = local_file.read(&mut buf) => {
                    res.map_err(|err| AppError::new(ErrorCode::WaFsIoError, format!("读取本地文件块失败：{err}")))?
                }
            };
            if read_n == 0 {
                break;
            }
            tokio::select! {
                _ = cancel.cancelled() => {
                    return Err(AppError::new(ErrorCode::WaOperationCanceled, "上传已取消"));
                }
                res = remote_file.write_all(&buf[..read_n]) => {
                    res.map_err(|err| AppError::new(ErrorCode::WaSftpRemoteError, format!("写入远端文件失败：{err}")))?;
                }
            }
            transferred += read_n as u64;

            if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                emit_progress(
                    sink,
                    task_id,
                    TransferDirection::Upload,
                    &local_str,
                    remote_path,
                    TransferState::Running,
                    transferred,
                    total_bytes,
                    started_at,
                );
                last_emit = Instant::now();
            }
        }
        remote_file
            .flush()
            .await
            .map_err(|err| AppError::new(ErrorCode::WaSftpRemoteError, format!("刷新远端文件失败：{err}")))?;
        Ok(())
    }
    .await;

    let _ = remote_file.close().await;
    upload_res?;

    debug!(
        module = "sftp",
        task_id = %task_id,
        bytes = transferred,
        "SFTP 文件上传完成"
    );
    emit_terminal(
        sink,
        task_id,
        TransferDirection::Upload,
        &local_str,
        remote_path,
        TransferState::Completed,
        transferred,
        total_bytes.max(transferred),
        None,
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn wait_if_paused(
    pause_rx: &mut watch::Receiver<bool>,
    cancel: &CancellationToken,
    sink: &Arc<dyn TransferProgressSink>,
    task_id: &str,
    direction: TransferDirection,
    local_str: &str,
    remote_path: &str,
    transferred: u64,
    total_bytes: u64,
) -> AppResult<()> {
    while *pause_rx.borrow() {
        sink.send(TransferProgress {
            task_id: task_id.to_string(),
            direction,
            local_path: local_str.to_string(),
            remote_path: remote_path.to_string(),
            state: TransferState::Paused,
            bytes_transferred: transferred,
            total_bytes,
            speed_bytes_per_sec: 0,
            error_message: None,
        });
        tokio::select! {
            _ = cancel.cancelled() => {
                return Err(AppError::new(ErrorCode::WaOperationCanceled, "传输已取消"));
            }
            changed = pause_rx.changed() => {
                if changed.is_err() {
                    break;
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn emit_progress(
    sink: &Arc<dyn TransferProgressSink>,
    task_id: &str,
    direction: TransferDirection,
    local_str: &str,
    remote_path: &str,
    state: TransferState,
    transferred: u64,
    total_bytes: u64,
    started_at: Instant,
) {
    let elapsed_secs = started_at.elapsed().as_secs_f64().max(0.05);
    let speed = (transferred as f64 / elapsed_secs) as u64;
    sink.send(TransferProgress {
        task_id: task_id.to_string(),
        direction,
        local_path: local_str.to_string(),
        remote_path: remote_path.to_string(),
        state,
        bytes_transferred: transferred,
        total_bytes,
        speed_bytes_per_sec: speed,
        error_message: None,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_terminal(
    sink: &Arc<dyn TransferProgressSink>,
    task_id: &str,
    direction: TransferDirection,
    local_str: &str,
    remote_path: &str,
    state: TransferState,
    transferred: u64,
    total_bytes: u64,
    error_message: Option<String>,
) {
    sink.send(TransferProgress {
        task_id: task_id.to_string(),
        direction,
        local_path: local_str.to_string(),
        remote_path: remote_path.to_string(),
        state,
        bytes_transferred: transferred,
        total_bytes,
        speed_bytes_per_sec: 0,
        error_message,
    });
}

/// 拼接 POSIX 风格远端路径，确保不出现双斜杠。
pub fn join_posix_path(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else {
        format!(
            "{}/{}",
            dir.trim_end_matches('/'),
            name.trim_start_matches('/')
        )
    }
}

/// 校验本地文件路径不包含 `..` 父目录穿越片段。
fn validate_local_target_path(path: &Path) -> AppResult<()> {
    if path.as_os_str().is_empty() {
        return Err(AppError::new(
            ErrorCode::WaSftpPathTraversal,
            "本地文件路径不能为空",
        ));
    }
    for comp in path.components() {
        if matches!(comp, std::path::Component::ParentDir) {
            return Err(AppError::new(
                ErrorCode::WaSftpPathTraversal,
                "本地文件路径包含非法 `..` 穿越片段，已拦截",
            ));
        }
    }
    Ok(())
}

fn sftp_err(prefix: &str, path: &str, err: impl std::fmt::Display) -> AppError {
    AppError::new(
        ErrorCode::WaSftpRemoteError,
        format!("{prefix}（{path}）：{err}"),
    )
}
