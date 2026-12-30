-- 迁移 v2：默认关闭“启动时恢复上次打开的标签页”，避免重开应用时自动恢复历史窗口/会话。
-- 用户如确有需要，仍可在「偏好设置」中手动重新开启。
UPDATE app_settings
SET value_json = replace(value_json, '"restoreTabsOnLaunch":true', '"restoreTabsOnLaunch":false')
WHERE key = 'app.settings.v1';
