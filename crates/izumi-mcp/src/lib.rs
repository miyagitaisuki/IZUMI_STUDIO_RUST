use std::path::PathBuf;
use std::sync::Arc;

use izumi_db::IzumiDb;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

pub struct McpContext {
    pub db: IzumiDb,
}

#[derive(Debug, Deserialize)]
struct RpcRequest {
    jsonrpc: String,
    #[serde(default)]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

fn ok_response(id: Value, result: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
    .to_string()
}

fn err_response(id: Value, code: i64, message: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
    .to_string()
}

fn tool_definitions() -> Value {
    json!({
        "tools": [
            {
                "name": "izumi_db_list_jobs",
                "description": "List lesson jobs stored in izumi-db SQLite",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "status": { "type": "string" },
                        "limit": { "type": "integer", "default": 20 }
                    }
                }
            },
            {
                "name": "izumi_gate_check",
                "description": "Run Gate 2 (director), Gate 3 (coder), or all checks",
                "inputSchema": {
                    "type": "object",
                    "required": ["lesson_dir"],
                    "properties": {
                        "lesson_dir": { "type": "string" },
                        "mode": { "type": "string", "enum": ["director", "coder", "all"] },
                        "strict": { "type": "boolean", "default": false }
                    }
                }
            }
        ]
    })
}

fn call_tool(params: &Value, ctx: &McpContext) -> Result<Value, (i64, String)> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| (-32602, "missing tool 'name'".to_string()))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    match name {
        "izumi_db_list_jobs" => {
            let status = args.get("status").and_then(Value::as_str);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(20);
            match ctx.db.list_jobs(status, limit) {
                Ok(jobs) => {
                    let text = serde_json::to_string_pretty(&jobs).unwrap_or_default();
                    Ok(json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": false
                    }))
                }
                Err(err) => Ok(json!({
                    "content": [{ "type": "text", "text": err.to_string() }],
                    "isError": true
                })),
            }
        }
        "izumi_gate_check" => {
            let dir_str = args
                .get("lesson_dir")
                .and_then(Value::as_str)
                .ok_or_else(|| (-32602, "missing 'lesson_dir' argument".to_string()))?;
            let path = PathBuf::from(dir_str);
            if !path.is_dir() {
                return Ok(json!({
                    "content": [{ "type": "text", "text": format!("Not found: {dir_str}") }],
                    "isError": true
                }));
            }
            let mode = args.get("mode").and_then(Value::as_str).unwrap_or("all");
            let strict = args.get("strict").and_then(Value::as_bool).unwrap_or(false);
            let report = match mode {
                "director" => izumi_gate::run_director_gate(&path, strict),
                "coder" => izumi_gate::run_coder_gate(&path, strict, None),
                _ => izumi_gate::run_all_gates(&path, strict, None),
            };
            let text = serde_json::to_string_pretty(&report).unwrap_or_default();
            Ok(json!({
                "content": [{ "type": "text", "text": text }],
                "isError": !report.passed
            }))
        }
        _ => Err((-32601, format!("unknown tool: {name}"))),
    }
}

/// Handles a single newline-delimited JSON-RPC 2.0 request line.
/// Returns `None` for JSON-RPC notifications (requests without `id`).
pub fn handle_jsonrpc_line(line: &str, ctx: &McpContext) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let req: RpcRequest = match serde_json::from_str(trimmed) {
        Ok(r) => r,
        Err(_) => return Some(err_response(Value::Null, -32700, "Parse error")),
    };

    if req.jsonrpc != "2.0" {
        return req
            .id
            .map(|id| err_response(id, -32600, "Invalid Request: jsonrpc must be 2.0"));
    }

    let id = req.id?;

    let resp = match req.method.as_str() {
        "initialize" => ok_response(
            id,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": {
                    "name": "izumi-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "tools/list" => ok_response(id, tool_definitions()),
        "tools/call" => match call_tool(&req.params, ctx) {
            Ok(result) => ok_response(id, result),
            Err((code, msg)) => err_response(id, code, &msg),
        },
        other => err_response(id, -32601, &format!("Method not found: {other}")),
    };

    Some(resp)
}

/// Chạy máy chủ MCP trên stdin/stdout cho tới khi stdin đóng.
///
/// Ownership: nhận `ctx` theo giá trị rồi bọc `Arc` để chia sẻ với task chặn luồng.
/// Borrowing: không giữ tham chiếu qua `.await`. Allocation: một `String` mỗi dòng đọc và mỗi
/// phản hồi. Clone: một `Arc::clone` mỗi request. Complexity: O(tổng số byte vào + ra).
pub async fn serve_stdio(ctx: McpContext) -> std::io::Result<()> {
    serve_lines(BufReader::new(tokio::io::stdin()), tokio::io::stdout(), ctx).await
}

/// Vòng lặp JSON-RPC tổng quát trên bất kỳ reader/writer async nào (để test không cần stdin thật).
///
/// Mỗi request chạy trong `spawn_blocking` vì `handle_jsonrpc_line` làm I/O chặn luồng (SQLite,
/// đọc file và parse TSX trong gate). Task luôn được `await` ngay nên request được xử lý tuần
/// tự, đúng thứ tự, và không có task chạy ngầm.
///
/// Ownership: `ctx` do hàm giữ (qua `Arc`); `line` được chuyển vào task. Borrowing: không.
/// Allocation: `String` mỗi dòng, `String` phản hồi. Clone: một `Arc::clone` mỗi request.
/// Complexity: O(tổng số byte vào + ra).
async fn serve_lines<R, W>(reader: R, mut writer: W, ctx: McpContext) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let ctx = Arc::new(ctx);
    let mut lines = reader.lines();

    while let Some(line) = lines.next_line().await? {
        let task_ctx = Arc::clone(&ctx); // CLONE_REASON: task chặn luồng cần 'static; Arc chỉ tăng bộ đếm
        let reply = tokio::task::spawn_blocking(move || handle_jsonrpc_line(&line, &task_ctx))
            .await
            .map_err(std::io::Error::other)?;
        if let Some(reply) = reply {
            writer.write_all(reply.as_bytes()).await?;
            writer.write_all(b"\n").await?;
            writer.flush().await?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ctx() -> McpContext {
        let db = IzumiDb::open_in_memory().expect("in-memory db");
        db.create_job("j1", "try-n2-1-8", "done", None)
            .expect("seed job");
        McpContext { db }
    }

    #[test]
    fn handles_initialize_notification_and_tools_list() {
        let ctx = test_ctx();

        let init = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            &ctx,
        )
        .expect("init reply");
        let parsed: Value = serde_json::from_str(&init).expect("valid json");
        assert_eq!(parsed["result"]["serverInfo"]["name"], "izumi-mcp");

        // Notification has no id -> must return None
        let notif = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            &ctx,
        );
        assert!(notif.is_none());

        let list = handle_jsonrpc_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, &ctx)
            .expect("list reply");
        let list_val: Value = serde_json::from_str(&list).expect("valid json");
        assert!(list_val["result"]["tools"].as_array().is_some());
    }

    #[test]
    fn calls_db_list_jobs_and_handles_errors() {
        let ctx = test_ctx();

        let call = handle_jsonrpc_line(
            concat!(
                r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","#,
                r#""params":{"name":"izumi_db_list_jobs","arguments":{"limit":5}}}"#
            ),
            &ctx,
        )
        .expect("call reply");
        let val: Value = serde_json::from_str(&call).expect("valid json");
        assert_eq!(val["result"]["isError"], false);

        let parse_err = handle_jsonrpc_line("{bad json", &ctx).expect("parse err");
        let err_val: Value = serde_json::from_str(&parse_err).expect("valid json");
        assert_eq!(err_val["error"]["code"], -32700);

        let unknown = handle_jsonrpc_line(
            r#"{"jsonrpc":"2.0","id":4,"method":"unknown/method"}"#,
            &ctx,
        )
        .expect("unknown method");
        let unk_val: Value = serde_json::from_str(&unknown).expect("valid json");
        assert_eq!(unk_val["error"]["code"], -32601);
    }

    /// Chạy `serve_lines` trên đầu vào cho trước và trả về các dòng phản hồi.
    async fn run_serve(input: &str) -> Vec<Value> {
        let mut output: Vec<u8> = Vec::new();
        serve_lines(BufReader::new(input.as_bytes()), &mut output, test_ctx())
            .await
            .expect("serve loop finishes at EOF");
        String::from_utf8(output)
            .expect("utf8 output")
            .lines()
            .map(|l| serde_json::from_str(l).expect("each reply is valid json"))
            .collect()
    }

    #[tokio::test]
    async fn serve_lines_empty_input_produces_no_output() {
        assert!(run_serve("").await.is_empty());
    }

    #[tokio::test]
    async fn serve_lines_single_request_gets_one_reply_and_notification_none() {
        let replies = run_serve(concat!(
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#,
            "\n",
        ))
        .await;
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0]["id"], 7);
        assert!(replies[0]["result"]["tools"].is_array());
    }

    #[tokio::test]
    async fn serve_lines_survives_invalid_input_and_keeps_serving() {
        let replies = run_serve(concat!(
            "{bad json\n",
            "\n",
            r#"{"jsonrpc":"1.0","id":1,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            "\n",
        ))
        .await;
        // Dòng trống bị bỏ qua; còn lại: parse error, jsonrpc sai phiên bản, rồi một reply hợp lệ.
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0]["error"]["code"], -32700);
        assert_eq!(replies[1]["error"]["code"], -32600);
        assert_eq!(replies[2]["id"], 2);
    }

    #[tokio::test]
    async fn serve_lines_large_input_keeps_order() {
        let mut input = String::new();
        for id in 0..500 {
            input.push_str(&format!(
                r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/list"}}"#
            ));
            input.push('\n');
        }
        let replies = run_serve(&input).await;
        assert_eq!(replies.len(), 500);
        for (expected, reply) in replies.iter().enumerate() {
            assert_eq!(reply["id"], expected);
        }
    }
}
