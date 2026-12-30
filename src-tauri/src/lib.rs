//! `weavow-mate` Tauri 2 应用壳装配入口（Level 0）。
//!
//! 负责初始化本地目录、脱敏滚动日志、SQLite WAL、macOS Keychain 凭据库、
//! 领域模块管理器、原生菜单与全部 M0 IPC Commands，并在退出时优雅释放全部资源。

mod commands;
mod logging;
mod menu;
mod state;

use std::env;
use std::sync::Arc;

use tauri::{Manager, RunEvent};
use tracing::{error, info};
use wa_core::SecretStore;
use wa_storage::{
    AppPaths, InMemorySecretStore, KeychainSecretStore, SqliteDatabase, StorageService,
};

use crate::logging::init_logging;
use crate::menu::build_native_menu;
use crate::state::AppState;

/// 启动 Weavow Mate 桌面应用主事件循环。
#[allow(clippy::expect_used)]
pub fn run() {
    let paths = match AppPaths::resolve() {
        Ok(p) => p,
        Err(err) => {
            eprintln!("解析应用目录失败：{err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = paths.ensure_dirs() {
        eprintln!("初始化应用目录失败：{err}");
        std::process::exit(1);
    }

    let _log_guard = match init_logging(&paths.log_dir, 7) {
        Ok(guard) => guard,
        Err(err) => {
            eprintln!("初始化日志系统失败：{err}");
            std::process::exit(1);
        }
    };

    let db = match SqliteDatabase::open(&paths.db_path) {
        Ok(db) => db,
        Err(err) => {
            error!(module = "storage", error = %err, "初始化本地 SQLite 失败，终止启动");
            std::process::exit(1);
        }
    };

    let secret_store: Arc<dyn SecretStore> = select_secret_store();
    let storage = StorageService::new(db, secret_store);
    let app_version = env!("CARGO_PKG_VERSION").to_string();
    let app_state = AppState::new(app_version.clone(), paths, storage);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .setup(move |app| {
            let native_menu = build_native_menu(app.handle())?;
            app.set_menu(native_menu)?;
            info!(
                module = "shell",
                version = %app_version,
                "Weavow Mate M0 应用壳初始化完成"
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::app_bootstrap,
            commands::app::app_settings_get,
            commands::app::app_settings_update,
            commands::app::app_diagnostics_export,
            commands::app::app_log_frontend_error,
            commands::workspace::workspace_layout_save,
            commands::workspace::workspace_snippet_list,
            commands::workspace::workspace_snippet_save,
            commands::workspace::workspace_snippet_delete,
            commands::connection::connection_group_list,
            commands::connection::connection_group_save,
            commands::connection::connection_group_delete,
            commands::connection::connection_list,
            commands::connection::connection_get,
            commands::connection::connection_save,
            commands::connection::connection_delete,
            commands::connection::connection_test,
            commands::connection::connection_export_sanitized,
            commands::connection::secret_delete,
            commands::json::json_document_open_text,
            commands::json::json_document_open_file,
            commands::json::json_document_close,
            commands::json::json_tab_close,
            commands::json::json_format,
            commands::json::json_transform_raw,
            commands::json::json_tree_slice,
            commands::json::json_expandable_paths,
            commands::json::json_query,
            commands::json::json_diff,
            commands::devtools::devtools_timestamp_convert,
            commands::devtools::devtools_codec_transform,
            commands::devtools::devtools_jwt_inspect,
            commands::devtools::devtools_regex_test,
            commands::devtools::devtools_hash_and_id,
            commands::devtools::devtools_text_diff,
            commands::ssh::ssh_session_open,
            commands::ssh::ssh_session_write,
            commands::ssh::ssh_session_resize,
            commands::ssh::ssh_session_close,
            commands::ssh::ssh_host_key_trust,
            commands::ssh::ssh_known_hosts_list,
            commands::ssh::ssh_known_hosts_delete,
            commands::ssh::ssh_forward_start,
            commands::ssh::ssh_forward_stop,
            commands::ssh::ssh_forward_list,
            commands::ssh::sftp_open,
            commands::ssh::sftp_open_from_ssh,
            commands::ssh::sftp_close,
            commands::ssh::sftp_list_dir,
            commands::ssh::sftp_fs_mutate,
            commands::ssh::sftp_file_read_text,
            commands::ssh::sftp_file_write_text,
            commands::ssh::sftp_transfer_start,
            commands::ssh::sftp_transfer_control,
            commands::db::db_session_open,
            commands::db::db_session_close,
            commands::db::db_metadata_list,
            commands::db::db_query_execute,
            commands::db::db_query_cancel,
            commands::db::db_result_export,
            commands::db::db_history_list,
            commands::redis::redis_session_open,
            commands::redis::redis_session_close,
            commands::redis::redis_select_db,
            commands::redis::redis_scan_keys,
            commands::redis::redis_key_get,
            commands::redis::redis_key_mutate,
            commands::redis::redis_command_execute,
            commands::es::es_session_open,
            commands::es::es_session_close,
            commands::es::es_cluster_overview,
            commands::es::es_indices_list,
            commands::es::es_index_detail,
            commands::es::es_index_action,
            commands::es::es_rest_execute,
            commands::es::es_history_list,
            commands::kafka::kafka_session_open,
            commands::kafka::kafka_session_close,
            commands::kafka::kafka_cluster_overview,
            commands::kafka::kafka_topics_list,
            commands::kafka::kafka_topic_detail,
            commands::kafka::kafka_topic_create,
            commands::kafka::kafka_topic_delete,
            commands::kafka::kafka_messages_fetch,
            commands::kafka::kafka_message_produce,
            commands::kafka::kafka_consumer_groups_list,
            commands::kafka::kafka_consumer_group_detail,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(app) => app,
        Err(err) => {
            error!(module = "shell", error = %err, "构建 Tauri 应用实例失败");
            std::process::exit(1);
        }
    };

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.graceful_shutdown_blocking();
            }
        }
    });
}

/// 按构建模式与环境变量选择凭据库实现：生产构建强制使用 macOS Keychain。
fn select_secret_store() -> Arc<dyn SecretStore> {
    #[cfg(debug_assertions)]
    {
        if env::var("WEAVOW_DISABLE_KEYCHAIN")
            .ok()
            .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1")
        {
            info!(
                module = "storage",
                "开发模式启用 WEAVOW_DISABLE_KEYCHAIN，使用内存凭据库"
            );
            return Arc::new(InMemorySecretStore::new());
        }
    }
    let _ = InMemorySecretStore::new;
    Arc::new(KeychainSecretStore::new())
}
