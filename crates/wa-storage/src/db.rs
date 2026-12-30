//! SQLite（bundled + WAL）连接管理、版本化内嵌迁移与 `spawn_blocking` 异步包装。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::{params, Connection};
use tracing::{info, warn};
use wa_core::{now_ms, AppError, AppResult, ErrorCode};

/// 单条内嵌 SQLite 迁移定义。
struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

/// 全量有序迁移清单（后续 M1/M2 追加更高版本号，禁止修改已发布的旧脚本）。
const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_init",
        sql: include_str!("../migrations/0001_init.sql"),
    },
    Migration {
        version: 2,
        name: "0002_disable_restore_tabs_default",
        sql: include_str!("../migrations/0002_disable_restore_tabs_default.sql"),
    },
];

/// 本地元数据 SQLite 数据库句柄封装。
///
/// 内部使用 `Mutex<Connection>` 串行化同步读写，对外通过 `spawn_blocking` 提供非阻塞异步调用，
/// 满足“严禁在 Tokio async worker 阻塞执行同步 SQLite I/O”的规范要求。
#[derive(Clone)]
pub struct SqliteDatabase {
    conn: Arc<Mutex<Connection>>,
    file_path: Option<PathBuf>,
}

impl SqliteDatabase {
    /// 打开指定路径的 SQLite 文件并自动执行 WAL 配置与内嵌迁移。
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|err| {
                AppError::new(
                    ErrorCode::WaFsIoError,
                    format!("创建数据库目录失败（{}）：{err}", parent.display()),
                )
            })?;
        }

        let conn = Connection::open(path)
            .map_err(|err| AppError::storage(format!("打开本地数据库失败：{err}")))?;
        configure_connection(&conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            file_path: Some(path.to_path_buf()),
        };
        db.run_migrations()?;
        Ok(db)
    }

    /// 打开纯内存 SQLite 数据库并执行迁移（专用于单元测试）。
    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()
            .map_err(|err| AppError::storage(format!("创建内存 SQLite 失败：{err}")))?;
        configure_connection(&conn)?;

        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            file_path: None,
        };
        db.run_migrations()?;
        Ok(db)
    }

    /// 在 `tokio::task::spawn_blocking` 线程池中安全执行同步数据库闭包。
    pub async fn exec<F, T>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let conn = Arc::clone(&self.conn);
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock();
            f(&mut guard)
        })
        .await
        .map_err(|err| {
            AppError::new(
                ErrorCode::WaInternalTaskPanicked,
                format!("本地存储工作线程异常中止：{err}"),
            )
        })?
    }

    /// 同步执行数据库闭包（供应用退出或同步初始化阶段使用）。
    pub fn exec_sync<F, T>(&self, f: F) -> AppResult<T>
    where
        F: FnOnce(&mut Connection) -> AppResult<T>,
    {
        let mut guard = self.conn.lock();
        f(&mut guard)
    }

    /// 在应用优雅退出前执行 WAL checkpoint，减少未合并日志残留。
    pub fn checkpoint_wal(&self) -> AppResult<()> {
        let guard = self.conn.lock();
        guard
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|err| AppError::storage(format!("执行 SQLite WAL checkpoint 失败：{err}")))
    }

    /// 执行尚未应用的版本化 SQL 迁移；文件数据库升级前自动创建备份副本。
    fn run_migrations(&self) -> AppResult<()> {
        let mut guard = self.conn.lock();
        guard
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS schema_migrations (
                    version INTEGER PRIMARY KEY NOT NULL,
                    name TEXT NOT NULL,
                    applied_at_ms INTEGER NOT NULL
                );",
            )
            .map_err(|err| AppError::storage(format!("初始化迁移版本表失败：{err}")))?;

        let current_version: i64 = guard
            .query_row(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                [],
                |row| row.get(0),
            )
            .map_err(|err| AppError::storage(format!("读取当前数据库迁移版本失败：{err}")))?;

        let pending: Vec<&Migration> = MIGRATIONS
            .iter()
            .filter(|m| m.version > current_version)
            .collect();

        if pending.is_empty() {
            return Ok(());
        }

        // 若既有文件库需要升级，先创建备份副本保护用户数据。
        if current_version > 0 {
            if let Some(db_path) = &self.file_path {
                if db_path.exists() {
                    let backup_path = db_path.with_extension(format!("db.bak.v{current_version}"));
                    if let Err(err) = fs::copy(db_path, &backup_path) {
                        warn!(
                            module = "storage",
                            backup = %backup_path.display(),
                            error = %err,
                            "数据库迁移前备份失败，继续前请留意"
                        );
                    }
                }
            }
        }

        for migration in pending {
            let tx = guard
                .transaction()
                .map_err(|err| AppError::storage(format!("开启迁移事务失败：{err}")))?;
            tx.execute_batch(migration.sql).map_err(|err| {
                AppError::storage(format!(
                    "执行迁移 {}（v{}）失败：{err}",
                    migration.name, migration.version
                ))
            })?;
            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at_ms) VALUES (?1, ?2, ?3)",
                params![migration.version, migration.name, now_ms()],
            )
            .map_err(|err| AppError::storage(format!("记录迁移版本失败：{err}")))?;
            tx.commit()
                .map_err(|err| AppError::storage(format!("提交迁移事务失败：{err}")))?;

            info!(
                module = "storage",
                version = migration.version,
                name = migration.name,
                "已应用本地 SQLite Schema 迁移"
            );
        }

        Ok(())
    }
}

/// 统一配置 SQLite WAL、外键约束与忙等待超时。
fn configure_connection(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = NORMAL;",
    )
    .map_err(|err| AppError::storage(format!("配置 SQLite 运行参数失败：{err}")))
}
