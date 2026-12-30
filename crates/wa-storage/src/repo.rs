//! 设置、工作区布局、连接分组与常用片段仓储。

use std::collections::HashSet;
use std::sync::Arc;

use rusqlite::{params, OptionalExtension};
use wa_core::{
    new_id, now_ms, AppError, AppResult, AppSettings, AppSettingsPatch, ConnectionGroup, GroupKind,
    ModuleId, SaveGroupInput, SaveSnippetInput, SavedSnippet, SecretStore, WorkspaceLayout,
};

use crate::SqliteDatabase;

const SETTINGS_ROW_KEY: &str = "app.settings.v1";
const WORKSPACE_ROW_ID: &str = "default";

/// 统一本地存储与凭据协调服务（连接与 Keychain 协同实现见 `connection_repo`）。
#[derive(Clone)]
pub struct StorageService {
    pub(crate) db: SqliteDatabase,
    pub(crate) secrets: Arc<dyn SecretStore>,
}

impl StorageService {
    /// 组装 SQLite 与凭据库构造存储服务。
    pub fn new(db: SqliteDatabase, secrets: Arc<dyn SecretStore>) -> Self {
        Self { db, secrets }
    }

    /// 返回底层数据库句柄（用于退出前 WAL checkpoint）。
    pub fn database(&self) -> &SqliteDatabase {
        &self.db
    }

    /// 返回底层凭据库引用。
    pub fn secret_store(&self) -> &Arc<dyn SecretStore> {
        &self.secrets
    }

    /// 读取完整应用设置，未初始化时返回默认值。
    pub async fn get_settings(&self) -> AppResult<AppSettings> {
        self.db
            .exec(|conn| {
                let raw: Option<String> = conn
                    .query_row(
                        "SELECT value_json FROM app_settings WHERE key = ?1",
                        params![SETTINGS_ROW_KEY],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|err| AppError::storage(format!("读取应用设置失败：{err}")))?;

                match raw {
                    Some(json) => serde_json::from_str(&json)
                        .map_err(|err| AppError::storage(format!("反序列化应用设置失败：{err}"))),
                    None => Ok(AppSettings::default()),
                }
            })
            .await
    }

    /// 校验并持久化应用设置局部变更。
    pub async fn update_settings(&self, patch: AppSettingsPatch) -> AppResult<AppSettings> {
        let mut settings = self.get_settings().await?;
        settings.apply_patch(patch)?;
        let to_save = settings.clone();

        self.db
            .exec(move |conn| {
                let json = serde_json::to_string(&to_save)
                    .map_err(|err| AppError::internal(format!("序列化应用设置失败：{err}")))?;
                conn.execute(
                    "INSERT INTO app_settings (key, value_json, updated_at_ms)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET
                        value_json = excluded.value_json,
                        updated_at_ms = excluded.updated_at_ms",
                    params![SETTINGS_ROW_KEY, json, now_ms()],
                )
                .map_err(|err| AppError::storage(format!("保存应用设置失败：{err}")))?;
                Ok(())
            })
            .await?;

        Ok(settings)
    }

    /// 按“启动时是否恢复上次打开标签页”策略返回启动工作区布局。
    ///
    /// 当 `restore_tabs` 为 `false` 时，保留用户侧边栏展开状态与宽度，但重置全部历史打开的标签页为全新默认工作台。
    pub async fn get_startup_workspace_layout(
        &self,
        restore_tabs: bool,
    ) -> AppResult<WorkspaceLayout> {
        let saved = self.get_workspace_layout().await?;
        if restore_tabs {
            return Ok(saved);
        }
        Ok(WorkspaceLayout {
            sidebar_open: saved.sidebar_open,
            sidebar_width: saved.sidebar_width,
            ..Default::default()
        })
    }

    /// 读取工作区布局并自动过滤指向已删除连接的失效标签页。
    pub async fn get_workspace_layout(&self) -> AppResult<WorkspaceLayout> {
        self.db
            .exec(|conn| {
                let raw: Option<String> = conn
                    .query_row(
                        "SELECT layout_json FROM workspace_state WHERE id = ?1",
                        params![WORKSPACE_ROW_ID],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|err| AppError::storage(format!("读取工作区布局失败：{err}")))?;

                let mut layout: WorkspaceLayout = match raw {
                    Some(json) => serde_json::from_str(&json).unwrap_or_default(),
                    None => WorkspaceLayout::default(),
                };

                let mut stmt = conn
                    .prepare("SELECT id FROM connections")
                    .map_err(|err| AppError::storage(format!("查询连接索引失败：{err}")))?;
                let valid_ids: HashSet<String> = stmt
                    .query_map([], |row| row.get::<_, String>(0))
                    .map_err(|err| AppError::storage(format!("遍历连接索引失败：{err}")))?
                    .filter_map(Result::ok)
                    .collect();

                layout.tabs.retain(|tab| match &tab.connection_id {
                    Some(conn_id) => valid_ids.contains(conn_id),
                    None => true,
                });

                if layout.tabs.is_empty() {
                    layout = WorkspaceLayout::default();
                } else if let Some(active) = &layout.active_tab_id {
                    if !layout.tabs.iter().any(|t| &t.id == active) {
                        layout.active_tab_id = layout.tabs.first().map(|t| t.id.clone());
                    }
                }

                Ok(layout)
            })
            .await
    }

    /// 持久化工作台布局与静态标签快照。
    pub async fn save_workspace_layout(&self, layout: WorkspaceLayout) -> AppResult<()> {
        self.db
            .exec(move |conn| {
                let active_module = enum_to_plain_str(&layout.active_module)?;
                let layout_json = serde_json::to_string(&layout)
                    .map_err(|err| AppError::internal(format!("序列化工作区布局失败：{err}")))?;
                conn.execute(
                    "INSERT INTO workspace_state (id, active_module, layout_json, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(id) DO UPDATE SET
                        active_module = excluded.active_module,
                        layout_json = excluded.layout_json,
                        updated_at_ms = excluded.updated_at_ms",
                    params![WORKSPACE_ROW_ID, active_module, layout_json, now_ms()],
                )
                .map_err(|err| AppError::storage(format!("保存工作区布局失败：{err}")))?;
                Ok(())
            })
            .await
    }

    /// 列出连接分组（支持按协议类型筛选）。
    pub async fn list_groups(&self, kind: Option<GroupKind>) -> AppResult<Vec<ConnectionGroup>> {
        self.db
            .exec(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, kind, parent_id, name, sort_order, created_at_ms, updated_at_ms
                         FROM connection_groups
                         ORDER BY sort_order ASC, name ASC",
                    )
                    .map_err(|err| AppError::storage(format!("查询连接分组失败：{err}")))?;

                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, Option<String>>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, i32>(4)?,
                            row.get::<_, i64>(5)?,
                            row.get::<_, i64>(6)?,
                        ))
                    })
                    .map_err(|err| AppError::storage(format!("读取连接分组失败：{err}")))?;

                let mut result = Vec::new();
                for item in rows {
                    let (id, kind_raw, parent_id, name, sort_order, created_at_ms, updated_at_ms) =
                        item.map_err(|err| AppError::storage(format!("解析分组行失败：{err}")))?;
                    let parsed_kind: GroupKind =
                        serde_json::from_str(&format!("\"{kind_raw}\"")).unwrap_or(GroupKind::All);
                    if let Some(filter) = kind {
                        if parsed_kind != filter && parsed_kind != GroupKind::All {
                            continue;
                        }
                    }
                    result.push(ConnectionGroup {
                        id,
                        kind: parsed_kind,
                        parent_id,
                        name,
                        sort_order,
                        created_at_ms,
                        updated_at_ms,
                    });
                }
                Ok(result)
            })
            .await
    }

    /// 新建或更新连接分组。
    pub async fn save_group(&self, input: SaveGroupInput) -> AppResult<ConnectionGroup> {
        let trimmed_name = input.name.trim().to_string();
        if trimmed_name.is_empty() {
            return Err(AppError::validation("分组名称不能为空"));
        }
        if trimmed_name.chars().count() > 64 {
            return Err(AppError::validation("分组名称不能超过 64 个字符"));
        }

        let now = now_ms();
        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(new_id);
        if input.parent_id.as_deref() == Some(id.as_str()) {
            return Err(AppError::validation("分组不能将自身设为父分组"));
        }

        let kind_str = enum_to_plain_str(&input.kind)?;
        let parent_id = input.parent_id.clone();
        let sort_order = input.sort_order;
        let kind = input.kind;

        self.db
            .exec(move |conn| {
                let existing_created: Option<i64> = conn
                    .query_row(
                        "SELECT created_at_ms FROM connection_groups WHERE id = ?1",
                        params![id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|err| AppError::storage(format!("查询分组是否存在失败：{err}")))?;

                let created_at_ms = existing_created.unwrap_or(now);
                conn.execute(
                    "INSERT INTO connection_groups (id, kind, parent_id, name, sort_order, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(id) DO UPDATE SET
                        kind = excluded.kind,
                        parent_id = excluded.parent_id,
                        name = excluded.name,
                        sort_order = excluded.sort_order,
                        updated_at_ms = excluded.updated_at_ms",
                    params![id, kind_str, parent_id, trimmed_name, sort_order, created_at_ms, now],
                )
                .map_err(|err| AppError::storage(format!("保存连接分组失败：{err}")))?;

                Ok(ConnectionGroup {
                    id,
                    kind,
                    parent_id,
                    name: trimmed_name,
                    sort_order,
                    created_at_ms,
                    updated_at_ms: now,
                })
            })
            .await
    }

    /// 删除指定连接分组（下属连接因外键自动回归未分组）。
    pub async fn delete_group(&self, group_id: String) -> AppResult<()> {
        self.db
            .exec(move |conn| {
                conn.execute(
                    "DELETE FROM connection_groups WHERE id = ?1",
                    params![group_id],
                )
                .map_err(|err| AppError::storage(format!("删除连接分组失败：{err}")))?;
                Ok(())
            })
            .await
    }

    /// 查询常用片段列表（支持按模块与关键字过滤）。
    pub async fn list_snippets(
        &self,
        module: Option<ModuleId>,
        query: Option<String>,
    ) -> AppResult<Vec<SavedSnippet>> {
        let kw = query.map(|q| q.trim().to_ascii_lowercase());
        self.db
            .exec(move |conn| {
                let mut stmt = conn
                    .prepare(
                        "SELECT id, module, title, content, tags_json, created_at_ms, updated_at_ms
                         FROM saved_snippets
                         ORDER BY updated_at_ms DESC",
                    )
                    .map_err(|err| AppError::storage(format!("查询常用片段失败：{err}")))?;

                let rows = stmt
                    .query_map([], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, String>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, String>(3)?,
                            row.get::<_, String>(4)?,
                            row.get::<_, i64>(5)?,
                            row.get::<_, i64>(6)?,
                        ))
                    })
                    .map_err(|err| AppError::storage(format!("读取常用片段失败：{err}")))?;

                let mut result = Vec::new();
                for item in rows {
                    let (id, mod_raw, title, content, tags_json, created_at_ms, updated_at_ms) =
                        item.map_err(|err| AppError::storage(format!("解析片段行失败：{err}")))?;
                    let parsed_mod: ModuleId =
                        serde_json::from_str(&format!("\"{mod_raw}\"")).unwrap_or(ModuleId::Json);
                    if let Some(m) = module {
                        if parsed_mod != m {
                            continue;
                        }
                    }
                    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
                    if let Some(term) = &kw {
                        if !term.is_empty()
                            && !title.to_ascii_lowercase().contains(term)
                            && !content.to_ascii_lowercase().contains(term)
                        {
                            continue;
                        }
                    }
                    result.push(SavedSnippet {
                        id,
                        module: parsed_mod,
                        title,
                        content,
                        tags,
                        created_at_ms,
                        updated_at_ms,
                    });
                }
                Ok(result)
            })
            .await
    }

    /// 新建或更新常用片段。
    pub async fn save_snippet(&self, input: SaveSnippetInput) -> AppResult<SavedSnippet> {
        let title = input.title.trim().to_string();
        if title.is_empty() {
            return Err(AppError::validation("片段标题不能为空"));
        }
        if input.content.trim().is_empty() {
            return Err(AppError::validation("片段内容不能为空"));
        }

        let id = input
            .id
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(new_id);
        let mod_str = enum_to_plain_str(&input.module)?;
        let tags: Vec<String> = input
            .tags
            .into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let tags_json = serde_json::to_string(&tags)
            .map_err(|err| AppError::internal(format!("序列化片段标签失败：{err}")))?;
        let now = now_ms();
        let module = input.module;
        let content = input.content;

        self.db
            .exec(move |conn| {
                let existing_created: Option<i64> = conn
                    .query_row(
                        "SELECT created_at_ms FROM saved_snippets WHERE id = ?1",
                        params![id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|err| AppError::storage(format!("查询片段是否存在失败：{err}")))?;
                let created_at_ms = existing_created.unwrap_or(now);

                conn.execute(
                    "INSERT INTO saved_snippets (id, module, title, content, tags_json, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                     ON CONFLICT(id) DO UPDATE SET
                        module = excluded.module,
                        title = excluded.title,
                        content = excluded.content,
                        tags_json = excluded.tags_json,
                        updated_at_ms = excluded.updated_at_ms",
                    params![id, mod_str, title, content, tags_json, created_at_ms, now],
                )
                .map_err(|err| AppError::storage(format!("保存常用片段失败：{err}")))?;

                Ok(SavedSnippet {
                    id,
                    module,
                    title,
                    content,
                    tags,
                    created_at_ms,
                    updated_at_ms: now,
                })
            })
            .await
    }

    /// 删除指定常用片段。
    pub async fn delete_snippet(&self, snippet_id: String) -> AppResult<()> {
        self.db
            .exec(move |conn| {
                conn.execute(
                    "DELETE FROM saved_snippets WHERE id = ?1",
                    params![snippet_id],
                )
                .map_err(|err| AppError::storage(format!("删除常用片段失败：{err}")))?;
                Ok(())
            })
            .await
    }
}

/// 将可序列化枚举转为不带外层双引号的纯文本值。
pub(crate) fn enum_to_plain_str<T: serde::Serialize>(value: &T) -> AppResult<String> {
    let raw = serde_json::to_string(value)
        .map_err(|err| AppError::internal(format!("序列化枚举值失败：{err}")))?;
    Ok(raw.trim_matches('"').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InMemorySecretStore;
    use wa_core::{TabState, ThemeMode};

    #[tokio::test]
    async fn test_settings_patch_and_workspace_orphan_tab_cleanup(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let db = SqliteDatabase::open_in_memory()?;
        let service = StorageService::new(db, Arc::new(InMemorySecretStore::new()));

        let updated = service
            .update_settings(AppSettingsPatch {
                theme: Some(ThemeMode::Dark),
                ui_font_size: Some(14),
                ..Default::default()
            })
            .await?;
        assert_eq!(updated.theme, ThemeMode::Dark);
        assert_eq!(updated.ui_font_size, 14);

        let invalid = service
            .update_settings(AppSettingsPatch {
                ui_font_size: Some(30),
                ..Default::default()
            })
            .await;
        assert!(invalid.is_err());

        service
            .save_workspace_layout(WorkspaceLayout {
                active_module: ModuleId::Database,
                sidebar_open: true,
                sidebar_width: 280,
                active_tab_id: Some("tab-ghost".to_string()),
                tabs: vec![
                    TabState {
                        id: "tab-json".to_string(),
                        module: ModuleId::Json,
                        title: "JSON".to_string(),
                        connection_id: None,
                        environment_tag: None,
                        pinned: false,
                    },
                    TabState {
                        id: "tab-ghost".to_string(),
                        module: ModuleId::Database,
                        title: "已删库".to_string(),
                        connection_id: Some("conn-non-existent".to_string()),
                        environment_tag: Some(wa_core::EnvironmentTag::Prod),
                        pinned: false,
                    },
                ],
            })
            .await?;

        let restored = service.get_workspace_layout().await?;
        assert_eq!(restored.tabs.len(), 1);
        assert_eq!(restored.tabs[0].id, "tab-json");
        assert_eq!(restored.active_tab_id.as_deref(), Some("tab-json"));

        // 当关闭启动恢复标签页时，保留侧边栏宽度但重置为全新默认工作台
        let fresh = service.get_startup_workspace_layout(false).await?;
        assert_eq!(fresh.sidebar_width, 280);
        assert_eq!(fresh.tabs.len(), 1);
        assert_eq!(fresh.tabs[0].id, "tab-welcome-json");
        Ok(())
    }

    #[tokio::test]
    async fn test_groups_and_snippets_crud_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
        let db = SqliteDatabase::open_in_memory()?;
        let service = StorageService::new(db, Arc::new(InMemorySecretStore::new()));

        let group = service
            .save_group(SaveGroupInput {
                id: None,
                kind: GroupKind::All,
                parent_id: None,
                name: "核心业务集群".to_string(),
                sort_order: 1,
            })
            .await?;
        let groups = service.list_groups(None).await?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "核心业务集群");

        service.delete_group(group.id).await?;
        assert!(service.list_groups(None).await?.is_empty());

        let snippet = service
            .save_snippet(SaveSnippetInput {
                id: None,
                module: ModuleId::Database,
                title: "查询慢 SQL".to_string(),
                content: "SHOW FULL PROCESSLIST;".to_string(),
                tags: vec!["mysql".to_string(), "诊断".to_string()],
            })
            .await?;
        let found = service
            .list_snippets(Some(ModuleId::Database), Some("processlist".to_string()))
            .await?;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, snippet.id);

        service.delete_snippet(snippet.id).await?;
        assert!(service.list_snippets(None, None).await?.is_empty());
        Ok(())
    }
}
