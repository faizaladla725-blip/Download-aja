//! Download Aja - backend (Rust + Axum)
//!
//! POST /api/resolve  { "url": "https://vt.tiktok.com/..." } -> info video tanpa watermark
//! GET  /api/download?u=<url cdn>&name=<nama file>           -> proxy unduhan (Content-Disposition: attachment)
//! Sisanya melayani file statis frontend (../frontend/dist).

use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{net::SocketAddr, time::Duration};
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};
use url::Url;

const DEFAULT_PROVIDER: &str = "https://www.tikwm.com/api/";
const UA: &str = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Mobile Safari/537.36";

/// Host yang boleh diproxy. Mencegah endpoint /api/download dipakai untuk SSRF.
const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "tikwm.com",
    "tiktokcdn.com",
    "tiktokcdn-us.com",
    "tiktokv.com",
    "tiktokv.us",
    "byteicdn.com",
    "muscdn.com",
];

#[derive(Clone)]
struct AppState {
    client: reqwest::Client,
    provider: String,
}

struct AppError(StatusCode, String);

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({ "error": self.1 }))).into_response()
    }
}

type ApiResult<T> = Result<T, AppError>;

fn err(code: StatusCode, msg: &str) -> AppError {
    AppError(code, msg.to_string())
}

fn host_matches(host: &str, list: &[&str]) -> bool {
    let host = host.to_ascii_lowercase();
    list.iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn download_host_ok(host: &str) -> bool {
    host_matches(host, ALLOWED_DOWNLOAD_HOSTS)
}

/// Ambil URL pertama dari teks yang di-paste (boleh ada caption di sekitarnya).
fn extract_url(input: &str) -> Option<Url> {
    let token = input
        .split_whitespace()
        .find(|t| t.starts_with("http") || t.contains("tiktok.com"))?;
    let token = token.trim_matches(|c: char| matches!(c, '"' | '\'' | '<' | '>' | ',' | '(' | ')'));
    let full = if token.starts_with("http") {
        token.to_string()
    } else {
        format!("https://{token}")
    };
    Url::parse(&full).ok()
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .filter(|x| !x.is_empty())
        .map(String::from)
}

fn absolute(provider: &str, path: &str) -> String {
    if path.starts_with("http") {
        return path.to_string();
    }
    let base = Url::parse(provider).ok();
    match base.and_then(|b| b.join(path).ok()) {
        Some(u) => u.to_string(),
        None => path.to_string(),
    }
}

#[derive(Deserialize)]
struct ResolveReq {
    url: String,
}

#[derive(Serialize)]
struct VideoInfo {
    id: String,
    title: String,
    author: String,
    author_id: String,
    avatar: Option<String>,
    cover: Option<String>,
    duration: u64,
    video: Option<String>,
    video_hd: Option<String>,
    music: Option<String>,
    images: Vec<String>,
}

async fn resolve(
    State(st): State<AppState>,
    Json(req): Json<ResolveReq>,
) -> ApiResult<Json<VideoInfo>> {
    let url = extract_url(&req.url).ok_or_else(|| {
        err(
            StatusCode::BAD_REQUEST,
            "Link-nya kayaknya salah. Coba paste ulang link TikTok-nya.",
        )
    })?;

    if !host_matches(url.host_str().unwrap_or(""), &["tiktok.com"]) {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Baru bisa link TikTok dulu ya (tiktok.com, vt.tiktok.com, vm.tiktok.com).",
        ));
    }

    let resp = st
        .client
        .post(&st.provider)
        .header(header::USER_AGENT, UA)
        .form(&[("url", url.as_str()), ("hd", "1")])
        .send()
        .await
        .map_err(|_| {
            err(
                StatusCode::BAD_GATEWAY,
                "Server pengambil video lagi susah dihubungi. Coba lagi bentar.",
            )
        })?;

    let v: Value = resp.json().await.map_err(|_| {
        err(
            StatusCode::BAD_GATEWAY,
            "Balasan dari server video tidak terbaca. Coba lagi bentar.",
        )
    })?;

    if v["code"].as_i64().unwrap_or(-1) != 0 {
        return Err(err(
            StatusCode::NOT_FOUND,
            "Videonya tidak ketemu. Cek apakah videonya publik dan link-nya masih aktif.",
        ));
    }

    let d = &v["data"];
    let images: Vec<String> = d["images"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|x| absolute(&st.provider, x))
                .collect()
        })
        .unwrap_or_default();

    let video = s(d, "play").map(|p| absolute(&st.provider, &p));
    if video.is_none() && images.is_empty() {
        return Err(err(
            StatusCode::NOT_FOUND,
            "Tidak ada video atau foto yang bisa diunduh dari link ini.",
        ));
    }

    let author = &d["author"];
    Ok(Json(VideoInfo {
        id: s(d, "id").unwrap_or_else(|| "video".into()),
        title: s(d, "title").unwrap_or_else(|| "Video TikTok".into()),
        author: s(author, "nickname").unwrap_or_default(),
        author_id: s(author, "unique_id").unwrap_or_default(),
        avatar: s(author, "avatar").map(|p| absolute(&st.provider, &p)),
        cover: s(d, "cover").map(|p| absolute(&st.provider, &p)),
        duration: d["duration"].as_u64().unwrap_or(0),
        video,
        video_hd: s(d, "hdplay").map(|p| absolute(&st.provider, &p)),
        music: s(d, "music").map(|p| absolute(&st.provider, &p)),
        images,
    }))
}

#[derive(Deserialize)]
struct DownloadQuery {
    u: String,
    name: Option<String>,
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .take(80)
        .collect();
    if cleaned.is_empty() {
        "download-aja.mp4".into()
    } else {
        cleaned
    }
}

async fn download(
    State(st): State<AppState>,
    Query(q): Query<DownloadQuery>,
) -> ApiResult<Response> {
    let url = Url::parse(&q.u).map_err(|_| err(StatusCode::BAD_REQUEST, "Link unduhan tidak valid."))?;
    if url.scheme() != "https" || !url.host_str().map_or(false, download_host_ok) {
        return Err(err(StatusCode::FORBIDDEN, "Sumber unduhan tidak diizinkan."));
    }

    let up = st
        .client
        .get(url)
        .header(header::USER_AGENT, UA)
        .send()
        .await
        .map_err(|_| err(StatusCode::BAD_GATEWAY, "Gagal mengambil file. Coba lagi."))?;

    if !up.status().is_success() {
        return Err(err(
            StatusCode::BAD_GATEWAY,
            "File-nya sudah kedaluwarsa. Proses link-nya lagi ya.",
        ));
    }

    let mut headers = HeaderMap::new();
    let ctype = up
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or(HeaderValue::from_static("application/octet-stream"));
    headers.insert(header::CONTENT_TYPE, ctype);
    if let Some(len) = up.headers().get(header::CONTENT_LENGTH) {
        headers.insert(header::CONTENT_LENGTH, len.clone());
    }
    let filename = sanitize_filename(q.name.as_deref().unwrap_or("download-aja.mp4"));
    if let Ok(cd) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        headers.insert(header::CONTENT_DISPOSITION, cd);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok((headers, Body::from_stream(up.bytes_stream())).into_response())
}

async fn health() -> &'static str {
    "ok"
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let ok = attempt.previous().len() < 5
                && attempt.url().scheme() == "https"
                && attempt.url().host_str().map_or(false, download_host_ok);
            if ok {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .expect("gagal membuat HTTP client");

    let state = AppState {
        client,
        provider: std::env::var("PROVIDER_URL").unwrap_or_else(|_| DEFAULT_PROVIDER.into()),
    };

    let static_dir = std::env::var("STATIC_DIR").unwrap_or_else(|_| "../frontend/dist".into());
    let index = format!("{static_dir}/index.html");
    let spa = ServeDir::new(&static_dir).not_found_service(ServeFile::new(index));

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/resolve", post(resolve))
        .route("/api/download", get(download))
        .fallback_service(spa)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let port: u16 = std::env::var("PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(8080);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Download Aja jalan di http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("port dipakai");
    axum::serve(listener, app).await.expect("server berhenti");
}
