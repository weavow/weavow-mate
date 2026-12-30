//! SSH 交互式 PTY 终端会话与微批输出防雪崩引擎。
//!
//! 将远端 PTY stdout / stderr 字节按 `12ms` 时间窗口或 `16 KiB` 字节阈值微批合并推送，
//! 防止高吞吐日志输出（如 `cat huge.log`）压垮前端 WebView IPC 通信。

use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use russh::client::Handle;
use russh::ChannelMsg;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};
use wa_core::{AppError, AppResult, ErrorCode, SessionState};

use crate::client::SshClientHandler;
use crate::model::{SshOutputChunk, SshStreamEventKind, TerminalOutputSink};

/// 微批合并最大缓冲字节阈值（16 KiB）。
const OUTPUT_BATCH_MAX_BYTES: usize = 16 * 1024;

/// 微批合并最大等待窗口（8ms，兼顾 vi/vim 按键低延迟与大日志背压）。
const OUTPUT_BATCH_WINDOW: Duration = Duration::from_millis(8);

/// PTY 控制写入指令。
enum PtyCommand {
    Write(Vec<u8>),
    Resize { cols: u32, rows: u32 },
    Close,
}

/// 活跃的 SSH PTY 终端会话句柄。
pub struct PtySession {
    cmd_tx: mpsc::Sender<PtyCommand>,
    cancel: CancellationToken,
}

impl PtySession {
    /// 在已认证 SSH 连接上开启 PTY Shell 通道并启动后台微批收发协程。
    pub async fn start(
        session_id: String,
        handle: Arc<Handle<SshClientHandler>>,
        term_type: &str,
        cols: u32,
        rows: u32,
        sink: Arc<dyn TerminalOutputSink>,
        parent_cancel: CancellationToken,
    ) -> AppResult<Self> {
        let channel = handle.channel_open_session().await.map_err(|err| {
            AppError::new(
                ErrorCode::WaNetConnectFailed,
                format!("打开 SSH 会话通道失败：{err}"),
            )
        })?;

        channel
            .request_pty(false, term_type, cols.max(20), rows.max(5), 0, 0, &[])
            .await
            .map_err(|err| {
                AppError::new(
                    ErrorCode::WaNetConnectFailed,
                    format!("请求远端 PTY 终端失败：{err}"),
                )
            })?;

        channel.request_shell(false).await.map_err(|err| {
            AppError::new(
                ErrorCode::WaNetConnectFailed,
                format!("启动远端交互 Shell 失败：{err}"),
            )
        })?;

        let (mut read_half, write_half) = channel.split();
        let (cmd_tx, mut cmd_rx) = mpsc::channel::<PtyCommand>(256);
        let cancel = parent_cancel.child_token();

        // 写入协程：顺序处理终端按键输入、窗口尺寸变更与优雅关闭。
        let write_cancel = cancel.clone();
        let sid_write = session_id.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = write_cancel.cancelled() => {
                        let _ = write_half.eof().await;
                        let _ = write_half.close().await;
                        break;
                    }
                    cmd = cmd_rx.recv() => {
                        match cmd {
                            Some(PtyCommand::Write(bytes)) => {
                                if let Err(err) = write_half.data_bytes(bytes).await {
                                    warn!(module = "ssh", session_id = %sid_write, error = %err, "写入 PTY 失败");
                                    break;
                                }
                            }
                            Some(PtyCommand::Resize { cols, rows }) => {
                                let _ = write_half.window_change(cols.max(20), rows.max(5), 0, 0).await;
                            }
                            Some(PtyCommand::Close) | None => {
                                let _ = write_half.eof().await;
                                let _ = write_half.close().await;
                                break;
                            }
                        }
                    }
                }
            }
        });

        // 读取协程：带 12ms / 16 KiB 微批合并，推送给前端 xterm.js。
        let read_cancel = cancel.clone();
        let sid_read = session_id.clone();
        tokio::spawn(async move {
            let mut batch = Vec::<u8>::with_capacity(OUTPUT_BATCH_MAX_BYTES);
            let mut flush_deadline: Option<Instant> = None;

            loop {
                let maybe_msg = if let Some(deadline) = flush_deadline {
                    tokio::select! {
                        _ = read_cancel.cancelled() => break,
                        _ = tokio::time::sleep_until(deadline) => {
                            flush_batch(&sid_read, &mut batch, &sink);
                            flush_deadline = None;
                            continue;
                        }
                        msg = read_half.wait() => msg,
                    }
                } else {
                    tokio::select! {
                        _ = read_cancel.cancelled() => break,
                        msg = read_half.wait() => msg,
                    }
                };

                match maybe_msg {
                    Some(ChannelMsg::Data { data })
                    | Some(ChannelMsg::ExtendedData { data, .. }) => {
                        batch.extend_from_slice(&data);
                        if batch.len() >= OUTPUT_BATCH_MAX_BYTES {
                            flush_batch(&sid_read, &mut batch, &sink);
                            flush_deadline = None;
                        } else if flush_deadline.is_none() {
                            flush_deadline = Some(Instant::now() + OUTPUT_BATCH_WINDOW);
                        }
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                        flush_batch(&sid_read, &mut batch, &sink);
                        sink.send(SshOutputChunk {
                            session_id: sid_read.clone(),
                            kind: SshStreamEventKind::State,
                            data_base64: None,
                            state: Some(SessionState::Disconnected),
                            message: Some("远端 Shell 会话已结束".to_string()),
                        });
                        read_cancel.cancel();
                        break;
                    }
                    _ => {}
                }
            }

            debug!(module = "ssh", session_id = %sid_read, "PTY 读取循环已退出");
        });

        Ok(Self { cmd_tx, cancel })
    }

    /// 向远端 PTY 发送输入字节（严禁记录内容到日志，避免泄漏用户输入的 `sudo` 密码）。
    pub async fn write(&self, bytes: Vec<u8>) -> AppResult<()> {
        self.cmd_tx
            .send(PtyCommand::Write(bytes))
            .await
            .map_err(|_| {
                AppError::new(ErrorCode::WaSessionDisconnected, "SSH 会话已断开，无法写入")
            })
    }

    /// 同步调整远端 PTY 窗口列数与行数。
    pub async fn resize(&self, cols: u32, rows: u32) -> AppResult<()> {
        self.cmd_tx
            .send(PtyCommand::Resize { cols, rows })
            .await
            .map_err(|_| AppError::new(ErrorCode::WaSessionDisconnected, "SSH 会话已断开"))
    }

    /// 优雅关闭当前 PTY 终端。
    pub async fn close(&self) {
        let _ = self.cmd_tx.send(PtyCommand::Close).await;
        self.cancel.cancel();
    }
}

fn flush_batch(session_id: &str, batch: &mut Vec<u8>, sink: &Arc<dyn TerminalOutputSink>) {
    if batch.is_empty() {
        return;
    }
    let encoded = STANDARD.encode(&*batch);
    batch.clear();
    sink.send(SshOutputChunk {
        session_id: session_id.to_string(),
        kind: SshStreamEventKind::Data,
        data_base64: Some(encoded),
        state: None,
        message: None,
    });
}
