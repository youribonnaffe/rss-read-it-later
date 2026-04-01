# RSS Read-It-Later Service

A minimal, lightweight Rust service for managing a personal "read it later" list via a simple HTTP API. Save URLs with optional titles and generate an RSS feed for reading them in your favorite RSS reader.

## Usage

### As a share sheet action on Apple devices

_Work in progress_

Using a shortcut to share a URL from your browser.

### Web Interface

Visit `http://localhost:8282/` in your browser to use the simple form to add URLs.

### API Endpoints

**Home page with form:**
```
GET /
```

**Add a URL to your list:**
```
GET /add?url=https://example.com&title=Example%20Article
```

Response: Success page with the saved title.

The `title` parameter is optional. If omitted, the service will attempt to fetch the page title from the HTML, falling back to the URL if extraction fails.

**Get RSS feed:**
```
GET /feed.xml
```

Response: RSS 2.0 feed with your saved URLs (newest first, max 1000 items).

### Example Usage

Add a few URLs:
```bash
curl "http://localhost:8282/add?url=https://example.com&title=Example"
curl "http://localhost:8282/add?url=https://github.com"
curl "http://localhost:8282/add?url=https://rust-lang.org"
```

View the RSS feed:
```bash
curl http://localhost:8282/feed.xml
```

Subscribe to the feed in your RSS reader:
```
http://<your-host>:8282/feed.xml
```

## How It Works

- URLs are stored as CSV in `feed.db` with columns: id, url, title, added_at
- The first line is a CSV header (automatically written on first URL added)
- Each subsequent line is a URL entry
- When a URL is added without a title, the service fetches the `<title>` tag from the webpage and uses that
- The `/feed.xml` endpoint reads and parses the CSV, sorts by newest first, and generates an RSS 2.0 feed (max 1000 items)
- File writes are serialized with a mutex lock to prevent corruption with concurrent requests
