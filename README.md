# Super simple Rust Read-It-Later RSS service

## Goals

- `GET /add?url=<URL>&title=<optional title>`: add URL to an append-only file
- `GET /feed.xml`: serve RSS feed generated from file
- minimal dependencies, works on Raspberry Pi 3B (armv7)

## Project setup

`Cargo.toml`:

```toml
[package]
name = "rss-read-it-later"
version = "0.1.0"
edition = "2021"

[dependencies]
axum = "0.7"
tokio = { version = "1", features = ["full"] }
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
chrono = { version = "0.4", features = ["serde"] }
uuid = { version = "1", features = ["v4"] }
```

`src/main.rs`:

```rust
use axum::{
    extract::Query,
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::Arc,
};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize)]
struct Item {
    id: String,
    url: String,
    title: String,
    added_at: String,
}

#[derive(Deserialize)]
struct AddParams {
    url: String,
    title: Option<String>,
}

struct AppState {
    file_path: PathBuf,
    lock: Mutex<()>,
}

#[tokio::main]
async fn main() {
    let state = Arc::new(AppState {
        file_path: PathBuf::from("feed.db"),
        lock: Mutex::new(()),
    });

    let app = Router::new()
        .route("/add", get(add_url))
        .route("/feed.xml", get(get_feed))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
    println!("Listening on {}", addr);
    axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await
        .unwrap();
}

async fn add_url(
    state: axum::extract::State<Arc<AppState>>,
    Query(params): Query<AddParams>,
) -> impl IntoResponse {
    let url = params.url.trim();
    if url.is_empty() {
        return (StatusCode::BAD_REQUEST, "url query param required").into_response();
    }

    let title = params
        .title
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| url.to_string());

    let item = Item {
        id: Uuid::new_v4().to_string(),
        url: url.to_string(),
        title,
        added_at: Utc::now().to_rfc3339(),
    };

    let json_line = serde_json::to_string(&item).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("serialization error: {}", e),
        )
    })?;

    let _guard = state.lock.lock().await;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&state.file_path)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("open error: {}", e)))?;

    writeln!(file, "{}", json_line)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("write error: {}", e)))?;

    let body = "<html><body>ok</body></html>";
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        Html(body.to_string()),
    )
        .into_response()
}

async fn get_feed(state: axum::extract::State<Arc<AppState>>) -> Response {
    let path = &state.file_path;
    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => {
            let body = generate_rss(Vec::new());
            return ([(header::CONTENT_TYPE, "application/rss+xml")], body).into_response();
        }
    };

    let reader = BufReader::new(file);
    let mut items = Vec::new();

    for line in reader.lines().flatten() {
        if let Ok(item) = serde_json::from_str::<Item>(&line) {
            items.push(item);
        }
    }

    items.sort_by(|a, b| b.added_at.cmp(&a.added_at));

    let rss = generate_rss(items);
    ([(header::CONTENT_TYPE, "application/rss+xml")], rss).into_response()
}

fn generate_rss(items: Vec<Item>) -> String {
    let last_build_date = Utc::now().to_rfc2822();
    let mut rss = String::new();

    rss += r#"<?xml version="1.0" encoding="UTF-8"?>"#;
    rss += "\n<rss version=\"2.0\">\n<channel>\n";
    rss += "<title>Read It Later</title>\n";
    rss += "<link>http://localhost:8080/</link>\n";
    rss += "<description>Simple RSS read-it-later items</description>\n";
    rss += &format!("<lastBuildDate>{}</lastBuildDate>\n", last_build_date);

    for item in items.into_iter().take(100) {
        rss += "<item>\n";
        rss += &format!("<title>{}</title>\n", xml_escape(&item.title));
        rss += &format!("<link>{}</link>\n", xml_escape(&item.url));
        rss += &format!("<guid isPermaLink=\"false\">{}</guid>\n", item.id);
        rss += &format!("<pubDate>{}</pubDate>\n", Utc::now().to_rfc2822());
        rss += "</item>\n";
    }

    rss += "</channel>\n</rss>\n";
    rss
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
```

## Run on Raspberry Pi 3B (armv7)

1. `rustup target add armv7-unknown-linux-gnueabihf`
2. install cross toolchain: `sudo apt install gcc-arm-linux-gnueabihf libc6-dev-armhf-cross`
3. in project create `.cargo/config.toml` with:

```toml
[target.armv7-unknown-linux-gnueabihf]
linker = "arm-linux-gnueabihf-gcc"
```

4. `cargo build --release --target armv7-unknown-linux-gnueabihf`
5. copy binary to Pi and run

## Usage

- `GET http://<pi>:8080/add?url=https://example.com&title=Example` returns HTML `ok`
- `GET http://<pi>:8080/feed.xml` returns RSS
