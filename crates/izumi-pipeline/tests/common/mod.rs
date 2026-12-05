//! Tiện ích dùng chung cho test `TexttsClient`: mock server và test drift với mã nguồn Python.
#![allow(dead_code)] // mỗi file test chỉ dùng một phần

use std::collections::BTreeSet;
use std::net::SocketAddr;

use axum::Router;
use serde_json::Value;
use tokio::net::TcpListener;

/// Chạy router trên cổng ngẫu nhiên, trả về địa chỉ.
pub async fn spawn(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind 127.0.0.1:0");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    addr
}

/// Đọc file Python của textts, `rel` tính từ `services/textts/`.
pub fn textts_source(rel: &str) -> String {
    let path = format!("{}/../../services/textts/{rel}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("không đọc được {path}: {e}"))
}

/// Tên trường (annotated) trong thân một class pydantic, lấy theo dòng thụt lề 4 khoảng trắng.
pub fn class_fields(src: &str, class: &str) -> BTreeSet<String> {
    let header = format!("class {class}(");
    let start = src
        .find(&header)
        .unwrap_or_else(|| panic!("không có {header}"));
    let mut out = BTreeSet::new();
    for line in src[start..].lines().skip(1) {
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            break; // hết class
        }
        let Some(rest) = line.strip_prefix("    ") else {
            continue;
        };
        if rest.starts_with(' ') {
            continue; // thân sâu hơn, không phải trường của class
        }
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() && rest[name.len()..].starts_with(':') {
            out.insert(name);
        }
    }
    out
}

/// Tập khoá của một object JSON.
pub fn keys_of(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .expect("phải là object JSON")
        .keys()
        .cloned()
        .collect()
}
