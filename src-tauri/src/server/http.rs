use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

use crate::server::pairing::{ConnectedDeviceInfo, PairSuccess, PairingError, PairingStore};
use crate::server::transfer::{
    PublicFileInfo, ServerEvent, TransferError, TransferManager, TransferStatus,
};
use crate::server::upload::{UploadError, UploadManager, UploadStatus};

/// Mobile pairing page embedded from `src-tauri/assets/connect.html` at compile time.
const CONNECT_PAGE_HTML: &str = include_str!("../../assets/connect.html");

/// Maximum JSON request body size accepted by JSON API endpoints (8 KiB).
const MAX_BODY_BYTES: usize = 8 * 1024;

/// Shared state injected into Axum handlers.
#[derive(Clone)]
pub struct HttpAppState {
    pub pairing: Arc<PairingStore>,
    pub transfer: Arc<TransferManager>,
    pub upload: Arc<UploadManager>,
}

/// JSON payload returned by `GET /health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub service: String,
    pub version: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    pub token: String,
    pub device_id: Option<String>,
    pub device_label: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressRequest {
    pub bytes_received: u64,
    pub status: Option<TransferStatus>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatResponse {
    pub ok: bool,
    pub server_time_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionsResponse {
    pub devices: Vec<ConnectedDeviceInfo>,
    pub count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilesResponse {
    pub files: Vec<PublicFileInfo>,
    pub count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiErrorResponse {
    pub error: String,
}

async fn health_handler() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        service: "rustdrop".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

async fn connect_page_handler() -> impl IntoResponse {
    (
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        Html(CONNECT_PAGE_HTML),
    )
}

async fn pair_handler(
    State(state): State<HttpAppState>,
    Json(payload): Json<PairRequest>,
) -> Response {
    match state
        .pairing
        .pair_device(
            &payload.token,
            payload.device_id.as_deref(),
            payload.device_label.as_deref(),
        )
        .await
    {
        Ok(success) => (StatusCode::OK, Json::<PairSuccess>(success)).into_response(),
        Err(err) => pairing_error_response(err),
    }
}

async fn heartbeat_handler(State(state): State<HttpAppState>, headers: HeaderMap) -> Response {
    let Some(token) = extract_bearer_token(&headers) else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state.pairing.record_heartbeat(token).await {
        Ok(server_time_ms) => (
            StatusCode::OK,
            Json(HeartbeatResponse {
                ok: true,
                server_time_ms,
            }),
        )
            .into_response(),
        Err(err) => pairing_error_response(err),
    }
}

async fn connections_handler(State(state): State<HttpAppState>, headers: HeaderMap) -> Response {
    if resolve_device(&state, &headers).await.is_none() {
        return pairing_error_response(PairingError::UnauthorizedSession);
    }

    let devices = state.pairing.list_connections().await;
    let count = devices.len();
    (StatusCode::OK, Json(ConnectionsResponse { devices, count })).into_response()
}

async fn list_files_handler(State(state): State<HttpAppState>, headers: HeaderMap) -> Response {
    if resolve_device(&state, &headers).await.is_none() {
        return pairing_error_response(PairingError::UnauthorizedSession);
    }

    let files = state.transfer.list_public_files().await;
    let count = files.len();
    (StatusCode::OK, Json(FilesResponse { files, count })).into_response()
}

async fn events_handler(State(state): State<HttpAppState>, headers: HeaderMap) -> Response {
    if resolve_device(&state, &headers).await.is_none() {
        return pairing_error_response(PairingError::UnauthorizedSession);
    }

    let (rx, permit) = match state.transfer.subscribe_events() {
        Ok(sub) => sub,
        Err(err) => return transfer_error_response(err),
    };

    let stream = BroadcastStream::new(rx).filter_map(move |item| {
        let _keep_permit = &permit;
        match item {
            Ok(event) => {
                let json = serde_json::to_string(&event).ok()?;
                let event_name = match event {
                    ServerEvent::FilesUpdated { .. } => "files_updated",
                    ServerEvent::TransferCancelled { .. } => "transfer_cancelled",
                };
                Some(Ok::<Event, Infallible>(
                    Event::default().event(event_name).data(json),
                ))
            }
            Err(_) => None,
        }
    });

    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(10)))
        .into_response()
}

async fn create_ticket_handler(
    State(state): State<HttpAppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, device_label)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state
        .transfer
        .create_download_ticket(&id, &device_id, &device_label)
        .await
    {
        Ok(ticket) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "url": format!("/api/dl/{ticket}"),
                "expiresInSec": 30
            })),
        )
            .into_response(),
        Err(err) => transfer_error_response(err),
    }
}

async fn download_by_ticket_handler(
    State(state): State<HttpAppState>,
    AxumPath(ticket): AxumPath<String>,
) -> Response {
    let download = match state.transfer.open_with_ticket(&ticket).await {
        Ok(dl) => dl,
        Err(err) => return transfer_error_response(err),
    };

    build_download_response(download)
}

async fn download_file_handler(
    State(state): State<HttpAppState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, device_label)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    let download = match state
        .transfer
        .open_for_download(&id, &device_id, &device_label)
        .await
    {
        Ok(dl) => dl,
        Err(err) => return transfer_error_response(err),
    };

    build_download_response(download)
}

fn build_download_response(download: crate::server::transfer::DownloadStream) -> Response {
    let disposition = format!("attachment; filename=\"{}\"", download.filename);
    let mut response = Response::new(Body::from_stream(download.stream));
    *response.status_mut() = StatusCode::OK;

    let resp_headers = response.headers_mut();
    resp_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        resp_headers.insert(header::CONTENT_DISPOSITION, value);
    }
    if let Ok(value) = HeaderValue::from_str(&download.size_bytes.to_string()) {
        resp_headers.insert(header::CONTENT_LENGTH, value);
    }
    if let Ok(value) = HeaderValue::from_str(&download.transfer_id) {
        resp_headers.insert(HeaderNameStatic::transfer_id(), value);
    }
    resp_headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    resp_headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    response
}

async fn transfer_progress_handler(
    State(state): State<HttpAppState>,
    AxumPath(transfer_id): AxumPath<String>,
    headers: HeaderMap,
    Json(payload): Json<ProgressRequest>,
) -> Response {
    let Some((device_id, _)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state
        .transfer
        .report_client_progress(
            &transfer_id,
            &device_id,
            payload.bytes_received,
            payload.status,
            payload.error,
        )
        .await
    {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => transfer_error_response(err),
    }
}

async fn transfer_cancel_handler(
    State(state): State<HttpAppState>,
    AxumPath(transfer_id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, _)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state
        .transfer
        .cancel_by_device(&transfer_id, &device_id)
        .await
    {
        Ok(cancelled) => (
            StatusCode::OK,
            Json(serde_json::json!({ "cancelled": cancelled })),
        )
            .into_response(),
        Err(err) => transfer_error_response(err),
    }
}

async fn upload_config_handler(State(state): State<HttpAppState>, headers: HeaderMap) -> Response {
    if resolve_device(&state, &headers).await.is_none() {
        return pairing_error_response(PairingError::UnauthorizedSession);
    }

    let enabled = state.upload.is_enabled().await;
    (
        StatusCode::OK,
        Json(serde_json::json!({ "enabled": enabled })),
    )
        .into_response()
}

async fn upload_file_handler(
    State(state): State<HttpAppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let Some((device_id, device_label)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    let raw_filename = headers
        .get("x-file-name")
        .and_then(|v| v.to_str().ok())
        .map(decode_uri_component)
        .unwrap_or_else(|| "upload.bin".to_string());

    let expected_size = headers
        .get("x-file-size")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            headers
                .get(header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
        })
        .unwrap_or(0);

    let provided_id = headers
        .get("x-upload-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let mut session = match state
        .upload
        .begin_upload(
            &raw_filename,
            expected_size,
            &device_id,
            &device_label,
            provided_id.as_deref(),
        )
        .await
    {
        Ok(s) => s,
        Err(err) => return upload_error_response(err),
    };

    let mut stream = body.into_data_stream();
    while let Some(chunk_result) = stream.next().await {
        if session.cancel_token.is_cancelled() {
            session
                .abort(UploadStatus::Cancelled, "Upload cancelled.".to_string())
                .await;
            return upload_error_response(UploadError::Cancelled);
        }

        let chunk = match chunk_result {
            Ok(bytes) => bytes,
            Err(err) => {
                let msg = format!("Connection interrupted: {err}");
                session.abort(UploadStatus::Failed, msg.clone()).await;
                return upload_error_response(UploadError::IoError(msg));
            }
        };

        if let Err(err) = session.write_chunk(&chunk).await {
            let status = if matches!(err, UploadError::Cancelled) {
                UploadStatus::Cancelled
            } else {
                UploadStatus::Failed
            };
            session.abort(status, err.to_string()).await;
            return upload_error_response(err);
        }
    }

    match session.finish().await {
        Ok(done) => (StatusCode::CREATED, Json(done)).into_response(),
        Err(err) => upload_error_response(err),
    }
}

async fn upload_status_handler(
    State(state): State<HttpAppState>,
    AxumPath(upload_id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, _)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state.upload.status_for_device(&upload_id, &device_id).await {
        Ok(status) => (StatusCode::OK, Json(status)).into_response(),
        Err(err) => upload_error_response(err),
    }
}

async fn upload_cancel_handler(
    State(state): State<HttpAppState>,
    AxumPath(upload_id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, _)) = resolve_device(&state, &headers).await else {
        return pairing_error_response(PairingError::UnauthorizedSession);
    };

    match state.upload.cancel_by_device(&upload_id, &device_id).await {
        Ok(cancelled) => (
            StatusCode::OK,
            Json(serde_json::json!({ "cancelled": cancelled })),
        )
            .into_response(),
        Err(err) => upload_error_response(err),
    }
}

struct HeaderNameStatic;

impl HeaderNameStatic {
    fn transfer_id() -> axum::http::HeaderName {
        axum::http::HeaderName::from_static("x-transfer-id")
    }
}

fn decode_uri_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_val(bytes[i + 1]);
            let lo = hex_val(bytes[i + 2]);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

async fn resolve_device(state: &HttpAppState, headers: &HeaderMap) -> Option<(String, String)> {
    let token = extract_bearer_token(headers)?;
    state.pairing.session_device(token).await
}

fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))?;
    let trimmed = token.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn pairing_error_response(err: PairingError) -> Response {
    let status = match err {
        PairingError::InvalidToken | PairingError::UnauthorizedSession => StatusCode::UNAUTHORIZED,
        PairingError::DeviceRevoked => StatusCode::FORBIDDEN,
        PairingError::BadRequest(_) => StatusCode::BAD_REQUEST,
        PairingError::PairingInactive => StatusCode::SERVICE_UNAVAILABLE,
        PairingError::RandomUnavailable => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ApiErrorResponse {
            error: err.to_string(),
        }),
    )
        .into_response()
}

fn transfer_error_response(err: TransferError) -> Response {
    let status = match err {
        TransferError::NotFound
        | TransferError::TransferNotFound
        | TransferError::SourceUnavailable => StatusCode::NOT_FOUND,
        TransferError::Forbidden | TransferError::PermissionDenied => StatusCode::FORBIDDEN,
        TransferError::TooManyDownloads => StatusCode::TOO_MANY_REQUESTS,
        TransferError::IoError(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ApiErrorResponse {
            error: err.to_string(),
        }),
    )
        .into_response()
}

fn upload_error_response(err: UploadError) -> Response {
    let status = match err {
        UploadError::DestinationNotSet | UploadError::InvalidDestination(_) => {
            StatusCode::BAD_REQUEST
        }
        UploadError::FileTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
        UploadError::TooManyUploads => StatusCode::TOO_MANY_REQUESTS,
        UploadError::NotFound => StatusCode::NOT_FOUND,
        UploadError::Forbidden => StatusCode::FORBIDDEN,
        UploadError::Cancelled => StatusCode::CONFLICT,
        UploadError::IoError(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(ApiErrorResponse {
            error: err.to_string(),
        }),
    )
        .into_response()
}

/// Constructs the Axum router for Phase 5.
///
/// The streaming upload route explicitly disables Axum's small JSON body limit so
/// large files stream straight to disk under `UploadManager`'s own limits.
pub fn build_router(
    pairing: Arc<PairingStore>,
    transfer: Arc<TransferManager>,
    upload: Arc<UploadManager>,
) -> Router {
    let state = HttpAppState {
        pairing,
        transfer,
        upload,
    };

    let json_routes = Router::new()
        .route("/health", get(health_handler))
        .route("/connect", get(connect_page_handler))
        .route("/api/pair", post(pair_handler))
        .route("/api/heartbeat", post(heartbeat_handler))
        .route("/api/connections", get(connections_handler))
        .route("/api/events", get(events_handler))
        .route("/api/files", get(list_files_handler))
        .route("/api/files/{id}/ticket", post(create_ticket_handler))
        .route("/api/dl/{ticket}", get(download_by_ticket_handler))
        .route("/api/files/{id}/download", get(download_file_handler))
        .route(
            "/api/transfers/{id}/progress",
            post(transfer_progress_handler),
        )
        .route("/api/transfers/{id}/cancel", post(transfer_cancel_handler))
        .route("/api/uploads/config", get(upload_config_handler))
        .route("/api/uploads/{id}/status", get(upload_status_handler))
        .route("/api/uploads/{id}/cancel", post(upload_cancel_handler))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES));

    let streaming_upload_route = Router::new()
        .route("/api/uploads", post(upload_file_handler))
        .layer(DefaultBodyLimit::disable());

    json_routes.merge(streaming_upload_route).with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use std::time::{SystemTime, UNIX_EPOCH};
    use tower::ServiceExt;

    fn test_app() -> (
        Router,
        Arc<PairingStore>,
        Arc<TransferManager>,
        Arc<UploadManager>,
    ) {
        let pairing = Arc::new(PairingStore::new());
        let transfer = Arc::new(TransferManager::new());
        let upload = Arc::new(UploadManager::new());
        let router = build_router(
            Arc::clone(&pairing),
            Arc::clone(&transfer),
            Arc::clone(&upload),
        );
        (router, pairing, transfer, upload)
    }

    async fn pair_test_device(pairing: &PairingStore, device_id: &str) -> PairSuccess {
        let token = match pairing.current_token().await {
            Some(existing) => existing,
            None => pairing.start_session().await.expect("start_session failed"),
        };
        pairing
            .pair_device(&token, Some(device_id), Some("Android Chrome"))
            .await
            .expect("pair_device failed")
    }

    #[tokio::test]
    async fn health_endpoint_returns_ok_json() {
        let (app, _, _, _) = test_app();
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/health")
                    .body(Body::empty())
                    .expect("failed to build request"),
            )
            .await
            .expect("router call failed");

        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn events_endpoint_requires_auth() {
        let (app, _, _, _) = test_app();
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/events")
                    .body(Body::empty())
                    .expect("request build failed"),
            )
            .await
            .expect("router call failed");
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn upload_requires_auth_and_saves_file_safely() {
        let (app, pairing, _, upload) = test_app();
        let phone = pair_test_device(&pairing, "phone-up-1").await;
        let other = pair_test_device(&pairing, "phone-up-2").await;

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dest = std::env::temp_dir().join(format!("rustdrop_http_up_{stamp}"));
        tokio::fs::create_dir_all(&dest).await.unwrap();
        upload.set_destination(Some(dest.clone())).await.unwrap();

        // Unauthorized upload rejected.
        let unauth = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/uploads")
                    .header("x-file-name", "test.txt")
                    .body(Body::from("secret"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

        // Authorized streaming upload succeeds and sanitizes traversal filename.
        let payload = b"hello from android streaming upload";
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/uploads")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", phone.session_token),
                    )
                    .header("x-file-name", "..%2F..%2Fnote.txt")
                    .header("x-file-size", payload.len().to_string())
                    .body(Body::from(&payload[..]))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::CREATED);

        let body_bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let body_text = String::from_utf8(body_bytes.to_vec()).unwrap();
        assert!(!body_text.contains(&dest.to_string_lossy().to_string()));
        let saved: crate::server::upload::PublicUploadStatus =
            serde_json::from_slice(&body_bytes).unwrap();
        assert_eq!(saved.filename, "note.txt");
        assert_eq!(saved.status, UploadStatus::Completed);
        assert_eq!(
            tokio::fs::read(dest.join("note.txt")).await.unwrap(),
            payload
        );

        // Another device cannot inspect or cancel the upload.
        let forbidden = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/uploads/{}/status", saved.id))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", other.session_token),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

        let _ = tokio::fs::remove_dir_all(&dest).await;
    }

    #[tokio::test]
    async fn files_download_progress_and_cancel_enforce_ownership() {
        let (app, pairing, transfer, _) = test_app();
        let phone_a = pair_test_device(&pairing, "phone-a").await;
        let phone_b = pair_test_device(&pairing, "phone-b").await;

        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp_path = std::env::temp_dir().join(format!("rustdrop_http4_{stamp}_sample.txt"));
        let expected_bytes = b"RustDrop Phase 5 streaming payload!";
        tokio::fs::write(&temp_path, expected_bytes)
            .await
            .expect("failed to write temp file");

        let shared = transfer
            .add_files(vec![temp_path.clone()])
            .await
            .expect("add_files failed");
        let file_id = shared[0].id.clone();

        let dl_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/files/{file_id}/download"))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", phone_a.session_token),
                    )
                    .body(Body::empty())
                    .expect("request build failed"),
            )
            .await
            .expect("router call failed");
        assert_eq!(dl_resp.status(), StatusCode::OK);

        let transfer_id = dl_resp
            .headers()
            .get("x-transfer-id")
            .and_then(|v| v.to_str().ok())
            .expect("x-transfer-id header should exist")
            .to_string();

        let forbidden_cancel = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/transfers/{transfer_id}/cancel"))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", phone_b.session_token),
                    )
                    .body(Body::empty())
                    .expect("request build failed"),
            )
            .await
            .expect("router call failed");
        assert_eq!(forbidden_cancel.status(), StatusCode::FORBIDDEN);

        let dl_bytes = dl_resp
            .into_body()
            .collect()
            .await
            .expect("stream read failed")
            .to_bytes();
        assert_eq!(&dl_bytes[..], expected_bytes);

        let prog_resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/transfers/{transfer_id}/progress"))
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", phone_a.session_token),
                    )
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "bytesReceived": expected_bytes.len(),
                            "status": "completed"
                        })
                        .to_string(),
                    ))
                    .expect("request build failed"),
            )
            .await
            .expect("router call failed");
        assert_eq!(prog_resp.status(), StatusCode::NO_CONTENT);

        let list = transfer.list_transfers().await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].status, TransferStatus::Completed);
        assert_eq!(
            list[0].client_bytes_received,
            Some(expected_bytes.len() as u64)
        );

        let _ = tokio::fs::remove_file(&temp_path).await;
    }

    #[tokio::test]
    async fn unknown_routes_return_not_found() {
        let (app, _, _, _) = test_app();
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/delete-everything")
                    .body(Body::empty())
                    .expect("failed to build request"),
            )
            .await
            .expect("router call failed");

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
