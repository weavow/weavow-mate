//! 基于纯 Rust `reqwest`（`rustls` + `ring`）的 Elasticsearch / OpenSearch 异步 HTTP 客户端。

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::sync::Once;
use std::time::{Duration, Instant};

use reqwest::header::{HeaderValue, AUTHORIZATION, CONTENT_TYPE};
use reqwest::{Certificate, Client, Method};
use secrecy::{ExposeSecret, SecretString};
use serde_json::Value;
use wa_core::{redact_sensitive_text, AppError, AppResult, ErrorCode, EsAuthMethod, TlsMode};

use crate::model::{
    EsClusterOverview, EsFieldMeta, EsIndexDetail, EsIndexSummary, EsNodeInfo, EsRestResponse,
};

static RUSTLS_INIT: Once = Once::new();

#[allow(deprecated)]
fn ensure_rustls_ring_provider() {
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Elasticsearch 建连参数。
pub struct EsConnectParams {
    /// 实际 TCP 目标地址（直连主机或 SSH 本地回环 `127.0.0.1`）。
    pub connect_host: String,
    /// 实际 TCP 端口。
    pub connect_port: u16,
    /// 认证方式。
    pub auth_method: EsAuthMethod,
    /// Basic 用户名。
    pub username: Option<String>,
    /// 密码 / API Key / Bearer Token（仅内存持有）。
    pub secret: Option<SecretString>,
    /// TLS 模式（`Disabled` 使用 HTTP，其余使用 HTTPS）。
    pub tls_mode: TlsMode,
    /// 可选路径前缀（如 `/es`）。
    pub base_path: Option<String>,
    /// 可选自定义 CA PEM 文件路径。
    pub ca_cert_path: Option<String>,
    /// 请求超时（毫秒）。
    pub request_timeout_ms: u64,
}

/// 活跃 Elasticsearch 异步 HTTP 客户端封装。
pub struct EsBackend {
    client: Client,
    base_url: String,
    scheme: String,
    auth_method: EsAuthMethod,
    username: Option<String>,
    secret: Option<SecretString>,
}

/// 服务端根路径 `/` 握手元信息。
pub struct EsRootHandshake {
    /// 集群名称。
    pub cluster_name: String,
    /// ES/OpenSearch 版本号。
    pub server_version: String,
    /// Lucene 版本号。
    pub lucene_version: String,
    /// 发行版标识。
    pub distribution: String,
}

impl EsBackend {
    /// 初始化异步 HTTP 客户端并请求 `/` 完成握手与认证探测。
    pub async fn connect(params: EsConnectParams) -> AppResult<(Self, EsRootHandshake)> {
        ensure_rustls_ring_provider();

        let scheme = if params.tls_mode == TlsMode::Disabled {
            "http"
        } else {
            "https"
        };
        let prefix = normalize_base_path(params.base_path.as_deref());
        let base_url = format!(
            "{scheme}://{}:{}{prefix}",
            params.connect_host, params.connect_port
        );

        let timeout = Duration::from_millis(params.request_timeout_ms.clamp(2_000, 120_000));
        let mut builder = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(timeout);

        if params.tls_mode == TlsMode::InsecureSkipVerify {
            builder = builder.danger_accept_invalid_certs(true);
        }

        if let Some(ca_raw) = params
            .ca_cert_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let expanded = expand_tilde_path(ca_raw);
            let pem = fs::read(&expanded).map_err(|err| {
                AppError::new(
                    ErrorCode::WaFsIoError,
                    format!("读取自定义 CA 证书失败（{expanded}）：{err}"),
                )
            })?;
            let cert = Certificate::from_pem(&pem).map_err(|err| {
                AppError::new(
                    ErrorCode::WaNetTlsHandshakeFailed,
                    format!("解析 CA PEM 证书失败：{err}"),
                )
            })?;
            builder = builder.add_root_certificate(cert);
        }

        let client = builder.build().map_err(|err| {
            AppError::new(
                ErrorCode::WaNetTlsHandshakeFailed,
                format!("初始化 Elasticsearch HTTP 客户端失败：{err}"),
            )
        })?;

        let backend = Self {
            client,
            base_url,
            scheme: scheme.to_string(),
            auth_method: params.auth_method,
            username: params.username,
            secret: params.secret,
        };

        let root_resp = backend.send_raw("GET", "/", None).await?;
        if root_resp.status == 401 || root_resp.status == 403 {
            return Err(AppError::new(
                ErrorCode::WaEsAuthFailed,
                format!(
                    "Elasticsearch 认证或权限校验失败（HTTP {}），请核对用户名、密码或 API Key",
                    root_resp.status
                ),
            ));
        }
        if !root_resp.ok {
            return Err(AppError::new(
                ErrorCode::WaNetConnectFailed,
                format!(
                    "Elasticsearch 握手返回异常状态 HTTP {}：{}",
                    root_resp.status,
                    truncate_snippet(&root_resp.body, 220)
                ),
            ));
        }

        let parsed: Value = serde_json::from_str(&root_resp.body).unwrap_or(Value::Null);
        let cluster_name = parsed
            .get("cluster_name")
            .and_then(Value::as_str)
            .unwrap_or("elasticsearch")
            .to_string();
        let ver_obj = parsed.get("version");
        let server_version = ver_obj
            .and_then(|v| v.get("number"))
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_string();
        let lucene_version = ver_obj
            .and_then(|v| v.get("lucene_version"))
            .and_then(Value::as_str)
            .unwrap_or("-")
            .to_string();
        let distribution = ver_obj
            .and_then(|v| v.get("distribution"))
            .and_then(Value::as_str)
            .unwrap_or("elasticsearch")
            .to_string();

        Ok((
            backend,
            EsRootHandshake {
                cluster_name,
                server_version,
                lucene_version,
                distribution,
            },
        ))
    }

    /// 返回当前协议（`http` / `https`）。
    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    /// 执行任意 REST / DSL 请求并返回完整状态码、耗时与格式化响应体。
    pub async fn send_raw(
        &self,
        method_str: &str,
        path: &str,
        body: Option<&str>,
    ) -> AppResult<EsRestResponse> {
        let verb = method_str.trim().to_ascii_uppercase();
        let method = Method::from_bytes(verb.as_bytes())
            .map_err(|_| AppError::validation(format!("不支持的 HTTP 方法：{method_str}")))?;

        let normalized_path = normalize_request_path(path);
        let url = format!("{}{}", self.base_url, normalized_path);

        let mut req = self.client.request(method, &url);
        req = self.apply_auth(req)?;

        if let Some(raw_body) = body {
            if !raw_body.trim().is_empty() {
                // `_bulk` 需要 NDJSON `application/x-ndjson`，其余统一 `application/json`
                let lower = normalized_path.to_ascii_lowercase();
                let ct = if lower.contains("_bulk") || lower.contains("_msearch") {
                    "application/x-ndjson"
                } else {
                    "application/json"
                };
                req = req
                    .header(CONTENT_TYPE, HeaderValue::from_static(ct))
                    .body(raw_body.to_string());
            }
        }

        let start = Instant::now();
        let resp = req.send().await.map_err(map_reqwest_error)?;
        let status = resp.status().as_u16();
        let ok = resp.status().is_success();
        let content_type = resp
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("text/plain")
            .to_string();
        let bytes = resp.bytes().await.map_err(map_reqwest_error)?;
        let duration_ms = start.elapsed().as_millis() as u64;
        let size_bytes = bytes.len();

        let text = String::from_utf8_lossy(&bytes).to_string();
        let (formatted, is_json) = match serde_json::from_str::<Value>(&text) {
            Ok(val) => (serde_json::to_string_pretty(&val).unwrap_or(text), true),
            Err(_) => (text, false),
        };

        Ok(EsRestResponse {
            status,
            ok,
            method: verb,
            path: normalized_path,
            content_type,
            body: formatted,
            is_json,
            duration_ms,
            size_bytes,
        })
    }

    /// 获取集群健康状态、汇总统计与节点列表。
    pub async fn fetch_overview(&self) -> AppResult<EsClusterOverview> {
        let health_resp = self.send_raw("GET", "/_cluster/health", None).await?;
        let health: Value = serde_json::from_str(&health_resp.body).unwrap_or(Value::Null);

        let stats_resp = self.send_raw("GET", "/_cluster/stats", None).await.ok();
        let stats: Value = stats_resp
            .as_ref()
            .filter(|r| r.ok)
            .and_then(|r| serde_json::from_str(&r.body).ok())
            .unwrap_or(Value::Null);

        let nodes_resp = self
            .send_raw(
                "GET",
                "/_cat/nodes?format=json&h=name,ip,node.role,master,heap.percent,ram.percent,cpu,load_1m",
                None,
            )
            .await
            .ok();

        let nodes: Vec<EsNodeInfo> = nodes_resp
            .as_ref()
            .filter(|r| r.ok)
            .and_then(|r| serde_json::from_str::<Vec<Value>>(&r.body).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|row| EsNodeInfo {
                name: json_str(&row, "name"),
                ip: json_str(&row, "ip"),
                node_role: json_str(&row, "node.role"),
                is_master: json_str(&row, "master") == "*",
                heap_percent: json_str(&row, "heap.percent"),
                ram_percent: json_str(&row, "ram.percent"),
                cpu: json_str(&row, "cpu"),
                load_1m: json_str(&row, "load_1m"),
            })
            .collect();

        let indices_stats = stats.get("indices");
        Ok(EsClusterOverview {
            cluster_name: health
                .get("cluster_name")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            status: health
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string(),
            number_of_nodes: json_u64(&health, "number_of_nodes"),
            number_of_data_nodes: json_u64(&health, "number_of_data_nodes"),
            active_primary_shards: json_u64(&health, "active_primary_shards"),
            active_shards: json_u64(&health, "active_shards"),
            relocating_shards: json_u64(&health, "relocating_shards"),
            initializing_shards: json_u64(&health, "initializing_shards"),
            unassigned_shards: json_u64(&health, "unassigned_shards"),
            indices_count: indices_stats.map(|i| json_u64(i, "count")).unwrap_or(0),
            docs_count: indices_stats
                .and_then(|i| i.get("docs"))
                .map(|d| json_u64(d, "count"))
                .unwrap_or(0),
            store_size_bytes: indices_stats
                .and_then(|i| i.get("store"))
                .map(|s| json_u64(s, "size_in_bytes"))
                .unwrap_or(0),
            nodes,
        })
    }

    /// 获取全部索引列表与别名映射（基于 `_cat/indices` 与 `_cat/aliases`）。
    pub async fn list_indices(&self) -> AppResult<Vec<EsIndexSummary>> {
        let idx_resp = self
            .send_raw(
                "GET",
                "/_cat/indices?format=json&bytes=b&h=index,health,status,uuid,pri,rep,docs.count,docs.deleted,store.size&s=index:asc",
                None,
            )
            .await?;
        if !idx_resp.ok {
            return Err(AppError::new(
                ErrorCode::WaEsRequestFailed,
                format!(
                    "查询索引列表失败（HTTP {}）：{}",
                    idx_resp.status,
                    truncate_snippet(&idx_resp.body, 220)
                ),
            ));
        }

        let mut alias_map: HashMap<String, Vec<String>> = HashMap::new();
        if let Ok(alias_resp) = self
            .send_raw("GET", "/_cat/aliases?format=json&h=alias,index", None)
            .await
        {
            if alias_resp.ok {
                if let Ok(items) = serde_json::from_str::<Vec<Value>>(&alias_resp.body) {
                    for item in items {
                        let alias = json_str(&item, "alias");
                        let index = json_str(&item, "index");
                        if !alias.is_empty() && !index.is_empty() {
                            alias_map.entry(index).or_default().push(alias);
                        }
                    }
                }
            }
        }

        let rows: Vec<Value> = serde_json::from_str(&idx_resp.body).unwrap_or_default();
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let index = json_str(&row, "index");
            if index.is_empty() {
                continue;
            }
            let aliases = alias_map.remove(&index).unwrap_or_default();
            let is_system = index.starts_with('.');
            out.push(EsIndexSummary {
                index,
                health: json_str(&row, "health"),
                status: json_str(&row, "status"),
                uuid: json_str(&row, "uuid"),
                pri: parse_str_u64(&json_str(&row, "pri")),
                rep: parse_str_u64(&json_str(&row, "rep")),
                docs_count: parse_str_u64(&json_str(&row, "docs.count")),
                docs_deleted: parse_str_u64(&json_str(&row, "docs.deleted")),
                store_size_bytes: parse_str_u64(&json_str(&row, "store.size")),
                aliases,
                is_system,
            });
        }
        Ok(out)
    }

    /// 读取单个索引的 `_mapping`、`_settings`、`_alias` 并解析字段列表。
    pub async fn get_index_detail(&self, index: &str) -> AppResult<EsIndexDetail> {
        let enc = encode_path_segment(index);
        let map_path = format!("/{enc}/_mapping");
        let set_path = format!("/{enc}/_settings");
        let alias_path = format!("/{enc}/_alias");
        let (map_res, set_res, alias_res) = tokio::join!(
            self.send_raw("GET", &map_path, None),
            self.send_raw("GET", &set_path, None),
            self.send_raw("GET", &alias_path, None),
        );

        let mapping_body = map_res.map(|r| r.body).unwrap_or_else(|_| "{}".to_string());
        let settings_body = set_res.map(|r| r.body).unwrap_or_else(|_| "{}".to_string());
        let aliases_body = alias_res
            .map(|r| r.body)
            .unwrap_or_else(|_| "{}".to_string());

        let mapping_val: Value = serde_json::from_str(&mapping_body).unwrap_or(Value::Null);
        let fields = extract_fields_from_mapping(&mapping_val);

        Ok(EsIndexDetail {
            index: index.to_string(),
            mapping_json: mapping_body,
            settings_json: settings_body,
            aliases_json: aliases_body,
            fields,
        })
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> AppResult<reqwest::RequestBuilder> {
        match self.auth_method {
            EsAuthMethod::None => Ok(req),
            EsAuthMethod::Basic => {
                let user = self.username.as_deref().unwrap_or("");
                let pass = self.secret.as_ref().map(|s| s.expose_secret());
                if user.is_empty() && pass.is_none() {
                    return Ok(req);
                }
                Ok(req.basic_auth(user, pass))
            }
            EsAuthMethod::ApiKey => {
                if let Some(ref sec) = self.secret {
                    let val = HeaderValue::from_str(&format!("ApiKey {}", sec.expose_secret()))
                        .map_err(|_| AppError::validation("API Key 包含非法 HTTP Header 字符"))?;
                    return Ok(req.header(AUTHORIZATION, val));
                }
                Ok(req)
            }
            EsAuthMethod::Bearer => {
                if let Some(ref sec) = self.secret {
                    return Ok(req.bearer_auth(sec.expose_secret()));
                }
                Ok(req)
            }
        }
    }
}

/// 从 Elasticsearch 6/7/8 或 OpenSearch 的 `_mapping` JSON 中递归提取全部扁平字段路径及类型。
pub fn extract_fields_from_mapping(root: &Value) -> Vec<EsFieldMeta> {
    let mut fields = BTreeMap::<String, String>::new();
    let Some(top_map) = root.as_object() else {
        return Vec::new();
    };

    for idx_val in top_map.values() {
        let Some(mappings) = idx_val.get("mappings").and_then(Value::as_object) else {
            continue;
        };
        if let Some(props) = mappings.get("properties").and_then(Value::as_object) {
            collect_properties("", props, &mut fields);
        } else {
            // 兼容 ES 6 带 `_doc` / 自定义 type 层级的旧版 mapping
            for type_obj in mappings.values() {
                if let Some(props) = type_obj.get("properties").and_then(Value::as_object) {
                    collect_properties("", props, &mut fields);
                }
            }
        }
    }

    fields
        .into_iter()
        .map(|(path, field_type)| EsFieldMeta { path, field_type })
        .collect()
}

fn collect_properties(
    prefix: &str,
    props: &serde_json::Map<String, Value>,
    out: &mut BTreeMap<String, String>,
) {
    for (name, def) in props {
        let full = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };

        if let Some(ft) = def.get("type").and_then(Value::as_str) {
            out.insert(full.clone(), ft.to_string());
        } else if def.get("properties").is_some() {
            out.insert(full.clone(), "object".to_string());
        }

        if let Some(sub_props) = def.get("properties").and_then(Value::as_object) {
            collect_properties(&full, sub_props, out);
        }
        if let Some(sub_fields) = def.get("fields").and_then(Value::as_object) {
            collect_properties(&full, sub_fields, out);
        }
    }
}

/// 规范化可选路径前缀（确保空串或 `/prefix` 且无尾部 `/`）。
pub fn normalize_base_path(raw: Option<&str>) -> String {
    let trimmed = raw.map(str::trim).unwrap_or("");
    if trimmed.is_empty() || trimmed == "/" {
        return String::new();
    }
    let no_trail = trimmed.trim_end_matches('/');
    if no_trail.starts_with('/') {
        no_trail.to_string()
    } else {
        format!("/{no_trail}")
    }
}

/// 规范化单次 REST 请求路径（确保以 `/` 开头）。
pub fn normalize_request_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "/".to_string();
    }
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// 对单个索引名路径段执行最小必要编码。
pub fn encode_path_segment(seg: &str) -> String {
    seg.trim()
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('#', "%23")
        .replace('?', "%3F")
        .replace('/', "%2F")
}

fn expand_tilde_path(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{home}/{rest}");
        }
    }
    raw.to_string()
}

fn json_str(obj: &Value, key: &str) -> String {
    match obj.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn json_u64(obj: &Value, key: &str) -> u64 {
    obj.get(key)
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or(0)
}

fn parse_str_u64(raw: &str) -> u64 {
    raw.trim().parse::<u64>().unwrap_or(0)
}

fn truncate_snippet(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let s: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{s}…")
    } else {
        s
    }
}

fn map_reqwest_error(err: reqwest::Error) -> AppError {
    let safe = redact_sensitive_text(&err.to_string());
    if err.is_timeout() {
        AppError::new(
            ErrorCode::WaOperationTimeout,
            format!("Elasticsearch 请求超时：{safe}"),
        )
    } else if err.is_connect() {
        AppError::new(
            ErrorCode::WaNetConnectFailed,
            format!("无法连接到 Elasticsearch 服务：{safe}"),
        )
    } else {
        AppError::new(
            ErrorCode::WaEsRequestFailed,
            format!("Elasticsearch HTTP 通信失败：{safe}"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_fields_from_es7_and_es6_mappings() {
        let es8 = serde_json::json!({
            "orders-2026": {
                "mappings": {
                    "properties": {
                        "order_id": { "type": "keyword" },
                        "amount": { "type": "double" },
                        "title": {
                            "type": "text",
                            "fields": {
                                "keyword": { "type": "keyword" }
                            }
                        },
                        "customer": {
                            "properties": {
                                "region": { "type": "keyword" }
                            }
                        }
                    }
                }
            }
        });

        let fields = extract_fields_from_mapping(&es8);
        assert!(fields.contains(&EsFieldMeta {
            path: "order_id".to_string(),
            field_type: "keyword".to_string(),
        }));
        assert!(fields.contains(&EsFieldMeta {
            path: "title.keyword".to_string(),
            field_type: "keyword".to_string(),
        }));
        assert!(fields.contains(&EsFieldMeta {
            path: "customer.region".to_string(),
            field_type: "keyword".to_string(),
        }));

        let es6 = serde_json::json!({
            "legacy": {
                "mappings": {
                    "_doc": {
                        "properties": {
                            "trace_id": { "type": "keyword" }
                        }
                    }
                }
            }
        });
        assert_eq!(
            extract_fields_from_mapping(&es6),
            vec![EsFieldMeta {
                path: "trace_id".to_string(),
                field_type: "keyword".to_string(),
            }]
        );
    }

    #[test]
    fn test_normalize_paths() {
        assert_eq!(normalize_base_path(None), "");
        assert_eq!(normalize_base_path(Some("/")), "");
        assert_eq!(normalize_base_path(Some("es/")), "/es");
        assert_eq!(normalize_request_path("_cat/indices"), "/_cat/indices");
        assert_eq!(normalize_request_path("  "), "/");
    }
}
