//! SQL 查询结果集本地导出器（支持 CSV / JSON / SQL INSERT，采用 `.weavow.part` 原子落盘）。

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;

use serde_json::{Map, Value};
use wa_core::{AppError, AppResult, ErrorCode};

use crate::model::{DbEngineKind, DbExportFormat, DbExportResult, DbQueryResult};

/// 将指定查询结果按格式原子写入本地文件。
pub fn export_query_result_to_file(
    result: &DbQueryResult,
    engine_kind: DbEngineKind,
    format: DbExportFormat,
    target_path: &Path,
    table_hint: Option<&str>,
) -> AppResult<DbExportResult> {
    if let Some(parent) = target_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|err| {
                AppError::new(ErrorCode::WaFsIoError, format!("创建导出目录失败：{err}"))
            })?;
        }
    }

    let part_path = target_path.with_extension(format!(
        "{}.weavow.part",
        target_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("export")
    ));

    let bytes_written = {
        let file = File::create(&part_path).map_err(|err| {
            AppError::new(
                ErrorCode::WaFsIoError,
                format!("创建临时导出文件失败：{err}"),
            )
        })?;
        let mut writer = BufWriter::new(file);
        match format {
            DbExportFormat::Csv => write_csv(&mut writer, result)?,
            DbExportFormat::Json => write_json(&mut writer, result)?,
            DbExportFormat::SqlInsert => {
                write_sql_insert(&mut writer, result, engine_kind, table_hint)?;
            }
        }
        writer.flush().map_err(|err| {
            AppError::new(
                ErrorCode::WaFsIoError,
                format!("刷新导出文件缓冲失败：{err}"),
            )
        })?;
        fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0)
    };

    if let Err(err) = fs::rename(&part_path, target_path) {
        let _ = fs::remove_file(&part_path);
        return Err(AppError::new(
            ErrorCode::WaFsIoError,
            format!("提交导出文件失败：{err}"),
        ));
    }

    Ok(DbExportResult {
        rows_exported: result.rows.len(),
        file_path: target_path.to_string_lossy().to_string(),
        size_bytes: bytes_written,
    })
}

fn write_csv<W: Write>(writer: &mut W, result: &DbQueryResult) -> AppResult<()> {
    // 写入列名表头
    for (idx, col) in result.columns.iter().enumerate() {
        if idx > 0 {
            write_io(writer.write_all(b","))?;
        }
        write_io(writer.write_all(escape_csv_field(&col.name).as_bytes()))?;
    }
    write_io(writer.write_all(b"\r\n"))?;

    // 写入全部结果行
    for row in &result.rows {
        for (idx, cell) in row.iter().enumerate() {
            if idx > 0 {
                write_io(writer.write_all(b","))?;
            }
            if let Some(text) = cell {
                write_io(writer.write_all(escape_csv_field(text).as_bytes()))?;
            }
        }
        write_io(writer.write_all(b"\r\n"))?;
    }
    Ok(())
}

fn escape_csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        let escaped = value.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        value.to_string()
    }
}

fn write_json<W: Write>(writer: &mut W, result: &DbQueryResult) -> AppResult<()> {
    let mut records = Vec::with_capacity(result.rows.len());
    for row in &result.rows {
        let mut obj = Map::with_capacity(result.columns.len());
        for (idx, col) in result.columns.iter().enumerate() {
            let val = match row.get(idx).and_then(|c| c.as_ref()) {
                Some(s) => Value::String(s.clone()),
                None => Value::Null,
            };
            obj.insert(col.name.clone(), val);
        }
        records.push(Value::Object(obj));
    }
    let json = serde_json::to_string_pretty(&records)
        .map_err(|err| AppError::internal(format!("序列化 JSON 导出结果失败：{err}")))?;
    write_io(writer.write_all(json.as_bytes()))?;
    write_io(writer.write_all(b"\n"))?;
    Ok(())
}

fn write_sql_insert<W: Write>(
    writer: &mut W,
    result: &DbQueryResult,
    engine_kind: DbEngineKind,
    table_hint: Option<&str>,
) -> AppResult<()> {
    let table_name = table_hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("exported_table");
    let quoted_table = quote_identifier(table_name, engine_kind);
    let quoted_cols: Vec<String> = result
        .columns
        .iter()
        .map(|c| quote_identifier(&c.name, engine_kind))
        .collect();
    let cols_clause = quoted_cols.join(", ");

    for row in &result.rows {
        let values: Vec<String> = row
            .iter()
            .map(|cell| match cell {
                None => "NULL".to_string(),
                Some(text) => format!("'{}'", text.replace('\'', "''")),
            })
            .collect();
        let line = format!(
            "INSERT INTO {quoted_table} ({cols_clause}) VALUES ({});\n",
            values.join(", ")
        );
        write_io(writer.write_all(line.as_bytes()))?;
    }
    Ok(())
}

fn quote_identifier(ident: &str, engine_kind: DbEngineKind) -> String {
    match engine_kind {
        DbEngineKind::Mysql => format!("`{}`", ident.replace('`', "``")),
        DbEngineKind::Postgresql => format!("\"{}\"", ident.replace('"', "\"\"")),
    }
}

fn write_io(res: std::io::Result<()>) -> AppResult<()> {
    res.map_err(|err| AppError::new(ErrorCode::WaFsIoError, format!("写入导出文件失败：{err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DbColumnMeta;

    #[test]
    fn test_export_csv_json_and_sql_insert() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let sample = DbQueryResult {
            query_id: "q-1".to_string(),
            columns: vec![
                DbColumnMeta {
                    name: "id".to_string(),
                    type_name: "BIGINT".to_string(),
                },
                DbColumnMeta {
                    name: "note".to_string(),
                    type_name: "VARCHAR".to_string(),
                },
            ],
            rows: vec![
                vec![
                    Some("9007199254740993".to_string()),
                    Some("hello, \"world\"\nO'Brien".to_string()),
                ],
                vec![Some("2".to_string()), None],
            ],
            row_count: 2,
            affected_rows: 0,
            truncated: false,
            execution_ms: 5,
            statement_type: "SELECT".to_string(),
            database: Some("app".to_string()),
            message: None,
        };

        let csv_path = dir.path().join("out.csv");
        let csv_res = export_query_result_to_file(
            &sample,
            DbEngineKind::Mysql,
            DbExportFormat::Csv,
            &csv_path,
            None,
        )?;
        assert_eq!(csv_res.rows_exported, 2);
        let csv_text = fs::read_to_string(&csv_path)?;
        assert!(csv_text.contains("9007199254740993,\"hello, \"\"world\"\"\nO'Brien\""));

        let json_path = dir.path().join("out.json");
        export_query_result_to_file(
            &sample,
            DbEngineKind::Postgresql,
            DbExportFormat::Json,
            &json_path,
            None,
        )?;
        let json_text = fs::read_to_string(&json_path)?;
        assert!(json_text.contains("\"9007199254740993\""));
        assert!(json_text.contains("\"note\": null"));

        let sql_path = dir.path().join("out.sql");
        export_query_result_to_file(
            &sample,
            DbEngineKind::Postgresql,
            DbExportFormat::SqlInsert,
            &sql_path,
            Some("orders"),
        )?;
        let sql_text = fs::read_to_string(&sql_path)?;
        assert!(sql_text.contains("INSERT INTO \"orders\" (\"id\", \"note\")"));
        assert!(sql_text.contains("O''Brien"));
        assert!(sql_text.contains("VALUES ('2', NULL);"));
        Ok(())
    }
}
