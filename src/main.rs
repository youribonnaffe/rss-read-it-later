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

    let addr = SocketAddr::from(([0, 0, 0, 0], 8282));
    println!("Listening on {}", addr);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

fn fetch_title_from_url(url: &str) -> Option<String> {
    let response = ureq::get(url).call().ok()?;
    let html_content = response.into_string().ok()?;
    let document = scraper::Html::parse_document(&html_content);

    let selector = scraper::Selector::parse("title").ok()?;
    document
        .select(&selector)
        .next()
        .and_then(|title_elem| title_elem.text().next())
        .map(|s: &str| s.trim().to_string())
}

async fn add_url(
    state: axum::extract::State<Arc<AppState>>,
    Query(params): Query<AddParams>,
) -> impl IntoResponse {
    let url = params.url.trim();
    if url.is_empty() {
        return (StatusCode::BAD_REQUEST, "url query param required").into_response();
    }

    let title = if let Some(t) = params.title.filter(|s| !s.trim().is_empty()) {
        t
    } else {
        // Try to fetch title from HTML, fallback to URL
        match fetch_title_from_url(url) {
            Some(html_title) => html_title,
            None => url.to_string(),
        }
    };

    let item = Item {
        id: Uuid::new_v4().to_string(),
        url: url.to_string(),
        title,
        added_at: Utc::now().to_rfc3339(),
    };

    let json_line = match serde_json::to_string(&item) {
        Ok(line) => line,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("serialization error: {}", e),
            )
                .into_response()
        }
    };

    let _guard = state.lock.lock().await;
    let mut file = match OpenOptions::new()
        .create(true)
        .append(true)
        .open(&state.file_path)
    {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("open error: {}", e),
            )
                .into_response()
        }
    };

    if let Err(e) = writeln!(file, "{}", json_line) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("write error: {}", e),
        )
            .into_response();
    }

    let body = format!(
        "<html><body><h1><i>{}</i> saved to read it later!</h1></body></html>",
        item.title
    );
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
        let pub_date = chrono::DateTime::parse_from_rfc3339(&item.added_at)
            .map(|dt| dt.to_rfc2822())
            .unwrap_or_else(|_| Utc::now().to_rfc2822());
        rss += &format!("<pubDate>{}</pubDate>\n", pub_date);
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
