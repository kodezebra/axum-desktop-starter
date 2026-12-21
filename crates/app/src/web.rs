use axum::{
    http::{
        header::{CACHE_CONTROL, CONTENT_TYPE},
        HeaderValue, StatusCode, Uri,
    },
    response::{IntoResponse, Response},
    Json,
};
use rust_embed::Embed;

#[derive(Embed)]
#[folder = "../../web/dist"]
struct Assets;

pub async fn serve(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };

    if let Some(asset) = Assets::get(path) {
        let mut response = asset.data.into_response();
        response.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static(content_type(path)),
        );
        // The shell page and icons must revalidate: without this,
        // browsers keep heuristically caching them and a rebuilt
        // frontend (new logo/favicon, new asset hashes in the HTML)
        // never reaches already-visited browsers/bookmarks.
        if matches!(path, "index.html" | "favicon.svg" | "favicon.ico" | "apple-touch-icon.png" | "favicon-32.png") {
            response.headers_mut().insert(
                CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            );
        } else if path.starts_with("assets/") {
            // Vite content-hashes filenames: the URL changes whenever
            // the bytes do, so these can be cached forever.
            response.headers_mut().insert(
                CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            );
        }
        return response;
    }

    // Unknown API paths stay JSON; everything else is an SPA route.
    if path.starts_with("api/") {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "not found" })),
        )
            .into_response();
    }

    match Assets::get("index.html") {
        Some(asset) => (
            StatusCode::OK,
            [
                (CONTENT_TYPE, "text/html; charset=utf-8"),
                (CACHE_CONTROL, "no-cache"),
            ],
            asset.data,
        )
            .into_response(),
        None => (StatusCode::NOT_FOUND, "frontend not built").into_response(),
    }
}

fn content_type(path: &str) -> &'static str {
    if let Some(ext) = path.rsplit('.').next() {
        return match ext.to_ascii_lowercase().as_str() {
            "html" => "text/html; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "js" | "mjs" => "text/javascript; charset=utf-8",
            "json" => "application/json",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "ico" => "image/x-icon",
            "woff2" => "font/woff2",
            "ttf" => "font/ttf",
            "wasm" => "application/wasm",
            _ => "application/octet-stream",
        };
    }
    "application/octet-stream"
}
