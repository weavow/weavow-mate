//! 应用全局状态容器与退出前优雅资源清理编排。

use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use wa_core::{
    ConnectionLookup, KnownHostStore, QueryHistoryStore, SessionLifecycle, TunnelProvider,
};
use wa_db::DbEngineManager;
use wa_devtools::DevToolsManager;
use wa_es::EsEngineManager;
use wa_json::JsonEngineManager;
use wa_kafka::KafkaEngineManager;
use wa_redis::RedisEngineManager;
use wa_ssh::SshEngineManager;
use wa_storage::{AppPaths, StorageService};

/// Tauri 全局托管状态（线程安全共享）。
pub struct AppState {
    /// 应用版本号。
    pub app_version: String,
    /// macOS 标准本地路径集合。
    pub paths: AppPaths,
    /// 本地 SQLite + Keychain 协同存储服务。
    pub storage: StorageService,
    /// 全局根取消令牌，退出时通知所有后台任务收束。
    pub root_cancel: CancellationToken,
    /// 注册的各工具模块生命周期管理器（用于统一优雅释放）。
    pub lifecycles: Vec<Arc<dyn SessionLifecycle>>,
    /// JSON 引擎管理器（文档池与虚拟树索引）。
    pub json_engine: Arc<JsonEngineManager>,
    /// 开发小工具引擎管理器（无状态纯计算模块，通过 lifecycles 统一注册）。
    #[allow(dead_code)]
    pub devtools_engine: Arc<DevToolsManager>,
    /// SSH / SFTP 与隧道引擎管理器。
    pub ssh_engine: Arc<SshEngineManager>,
    /// 数据库引擎管理器（MySQL / PostgreSQL）。
    pub db_engine: Arc<DbEngineManager>,
    /// Redis 可视化与 CLI 引擎管理器。
    pub redis_engine: Arc<RedisEngineManager>,
    /// Elasticsearch 可视化与 REST/DSL 引擎管理器。
    pub es_engine: Arc<EsEngineManager>,
    /// Kafka 可视化客户端引擎管理器。
    pub kafka_engine: Arc<KafkaEngineManager>,
}

impl AppState {
    /// 装配全部底层存储与领域模块管理器。
    pub fn new(app_version: String, paths: AppPaths, storage: StorageService) -> Self {
        let root_cancel = CancellationToken::new();
        let json_engine = Arc::new(JsonEngineManager::new());
        let devtools_engine = Arc::new(DevToolsManager::new());

        let storage_arc = Arc::new(storage.clone());
        let lookup: Arc<dyn ConnectionLookup> = storage_arc.clone();
        let known_hosts: Arc<dyn KnownHostStore> = storage_arc.clone();
        let history_store: Arc<dyn QueryHistoryStore> = storage_arc;
        let secrets = storage.secret_store().clone();

        let ssh_engine = Arc::new(SshEngineManager::new(
            lookup.clone(),
            secrets.clone(),
            known_hosts,
            3,
            root_cancel.clone(),
        ));
        let tunnel_provider: Arc<dyn TunnelProvider> = ssh_engine.clone();
        let db_engine = Arc::new(DbEngineManager::new(
            lookup.clone(),
            secrets.clone(),
            tunnel_provider.clone(),
            history_store.clone(),
            root_cancel.clone(),
        ));
        let redis_engine = Arc::new(RedisEngineManager::new(
            lookup.clone(),
            secrets.clone(),
            tunnel_provider.clone(),
            root_cancel.clone(),
        ));
        let es_engine = Arc::new(EsEngineManager::new(
            lookup.clone(),
            secrets.clone(),
            tunnel_provider.clone(),
            history_store.clone(),
            root_cancel.clone(),
        ));
        let kafka_engine = Arc::new(KafkaEngineManager::new(
            lookup,
            secrets,
            tunnel_provider,
            history_store,
            root_cancel.clone(),
        ));

        let lifecycles: Vec<Arc<dyn SessionLifecycle>> = vec![
            json_engine.clone(),
            devtools_engine.clone(),
            db_engine.clone(),
            redis_engine.clone(),
            es_engine.clone(),
            kafka_engine.clone(),
            // SSH 隧道管理器放最后释放，避免上层 DB/Redis/ES/Kafka 会话正在收尾时隧道先断开。
            ssh_engine.clone(),
        ];

        Self {
            app_version,
            paths,
            storage,
            root_cancel,
            lifecycles,
            json_engine,
            devtools_engine,
            ssh_engine,
            db_engine,
            redis_engine,
            es_engine,
            kafka_engine,
        }
    }

    /// 退出前优雅回收所有模块连接、取消后台任务并执行 SQLite WAL checkpoint。
    pub fn graceful_shutdown_blocking(&self) {
        self.root_cancel.cancel();

        let lifecycles = self.lifecycles.clone();
        let shutdown_future = async move {
            for manager in lifecycles {
                let active = manager.active_count();
                if active > 0 {
                    info!(
                        module = manager.module_name(),
                        active_sessions = active,
                        "正在关闭模块活跃会话"
                    );
                }
                manager.shutdown_all().await;
            }
        };

        // 限制在 3 秒内完成全部清理，避免阻塞 macOS 正常退出。
        tauri::async_runtime::block_on(async {
            if tokio::time::timeout(Duration::from_secs(3), shutdown_future)
                .await
                .is_err()
            {
                warn!(
                    module = "shell",
                    "部分后台会话未在 3s 窗口内完成清理，继续退出"
                );
            }
        });

        if let Err(err) = self.storage.database().checkpoint_wal() {
            warn!(module = "storage", error = %err, "退出前执行 SQLite WAL checkpoint 失败");
        } else {
            info!(
                module = "shell",
                "应用资源回收与 SQLite WAL checkpoint 已完成"
            );
        }
    }
}
