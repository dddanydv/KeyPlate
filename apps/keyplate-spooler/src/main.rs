mod accounting;
mod auth;
mod hotfolder;
mod ipp_server;
mod mdns;
mod mobile_ui;
mod model;
mod openapi;
mod store;
mod updater;
mod webhooks;
mod worker;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path as AxumPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use clap::Parser;
use futures_util::{Stream, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use tokio_util::io::ReaderStream;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tracing::info;
use uuid::Uuid;

use crate::accounting::{AccountingReport, AccountingStore};
use crate::auth::{AuthContext, AuthStore, PublicUser, Role, extract_token};
use crate::ipp_server::IppVirtualPrinter;
use crate::webhooks::{PublicWebhook, WebhookStore};
use crate::model::{SpoolEvent, SpoolHealth, SpoolJob, SpoolJobStatus};
use crate::store::{SpoolStore, sanitize_file_name, unix_now};

#[derive(Debug, Parser)]
#[command(name = "keyplate-spooler", about = "Spooler di rete leggero per Keyplate")]
struct Cli {
    /// Indirizzo e porta HTTP di ascolto (es. 0.0.0.0:8740).
    #[arg(long, env = "KEYPLATE_SPOOLER_BIND", default_value = "0.0.0.0:8740")]
    bind: SocketAddr,

    /// Cartella persistente per index.json, sorgenti, utenti, accounting e stream elaborati.
    #[arg(long, env = "KEYPLATE_SPOOLER_DATA", default_value = "./keyplate-spooler-data")]
    data_dir: PathBuf,

    /// Dimensione massima accettata per un singolo file caricato (MB).
    #[arg(long, env = "KEYPLATE_SPOOLER_MAX_MB", default_value_t = 512)]
    max_upload_mb: u64,

    /// Token statico opzionale (header X-Keyplate-Token) per proteggere la coda in LAN.
    #[arg(long, env = "KEYPLATE_SPOOLER_TOKEN")]
    token: Option<String>,

    /// Utente admin iniziale opzionale (attiva la modalità multiutente se non esistono utenti).
    #[arg(long, env = "KEYPLATE_ADMIN_USER")]
    admin_user: Option<String>,

    /// Password admin iniziale (usata insieme a --admin-user).
    #[arg(long, env = "KEYPLATE_ADMIN_PASS")]
    admin_password: Option<String>,

    /// Cartella Hot Folder (default: <data_dir>/hotfolder).
    #[arg(long, env = "KEYPLATE_SPOOLER_HOT_FOLDER")]
    hot_folder: Option<PathBuf>,

    /// Cartella opzionale con la build statica di apps/keyplate-ui/dist.
    #[arg(long, env = "KEYPLATE_UI_DIR")]
    ui_dir: Option<PathBuf>,

    /// Nome pubblicizzato dalla Stampante Virtuale IPP (/ipp/print -> Hold Queue).
    #[arg(long, env = "KEYPLATE_IPP_NAME", default_value = "Keyplate Studio Hold")]
    ipp_name: String,

    /// Disabilita l'annuncio zero-config mDNS / DNS-SD (_ipp._tcp) sulla rete locale.
    #[arg(long, env = "KEYPLATE_MDNS_DISABLE", default_value_t = false)]
    no_mdns: bool,

    /// Hostname .local opzionale pubblicizzato via mDNS (default: hostname macchina).
    #[arg(long, env = "KEYPLATE_MDNS_HOST")]
    mdns_host: Option<String>,

    /// URL webhook opzionale notificato su job.created, job.printed e job.error.
    #[arg(long, env = "KEYPLATE_WEBHOOK_URL")]
    webhook_url: Option<String>,

    /// Recupero emergenza: reimposta la password di un utente (usato con --new-password) ed esce.
    #[arg(long)]
    reset_password: Option<String>,

    /// Nuova password per --reset-password (min. 6 caratteri).
    #[arg(long)]
    new_password: Option<String>,

    /// Controlla se esiste una nuova release di keyplate-spooler su GitHub ed esce.
    #[arg(long, default_value_t = false)]
    check_update: bool,

    /// Scarica e installa l'ultima release di keyplate-spooler su questo server ed esce.
    #[arg(long, default_value_t = false)]
    self_update: bool,

    /// Richiede autenticazione HTTP Basic/Token anche sulla Stampante Virtuale IPP (/ipp/print).
    #[arg(long, env = "KEYPLATE_IPP_REQUIRE_AUTH", default_value_t = false)]
    ipp_require_auth: bool,
}

#[derive(Clone)]
struct AppState {
    store: SpoolStore,
    auth: AuthStore,
    accounting: AccountingStore,
    ipp: IppVirtualPrinter,
    webhooks: WebhookStore,
    max_upload_bytes: u64,
    ipp_require_auth: bool,
    ui_dir: Option<PathBuf>,
}

#[derive(Debug, Deserialize)]
struct UploadQuery {
    file_name: String,
    #[serde(default)]
    printer_id: String,
    #[serde(default)]
    printer_name: String,
    #[serde(default)]
    printer_ip: String,
    #[serde(default = "default_raw_port")]
    raw_port: u16,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    project_tag: Option<String>,
    #[serde(default)]
    paper_label: String,
    #[serde(default)]
    engine_label: String,
    #[serde(default)]
    summary: String,
    #[serde(default = "default_copies")]
    copies: u32,
}

#[derive(Debug, Deserialize)]
struct PayloadQuery {
    #[serde(default)]
    auto_print: bool,
    #[serde(default)]
    payload_ext: String,
    #[serde(default)]
    printer_id: Option<String>,
    #[serde(default)]
    printer_name: Option<String>,
    #[serde(default)]
    printer_ip: Option<String>,
    #[serde(default)]
    raw_port: Option<u16>,
    #[serde(default)]
    paper_label: Option<String>,
    #[serde(default)]
    engine_label: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    project_tag: Option<String>,
    #[serde(default)]
    copies: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct SubmitDirectQuery {
    file_name: String,
    #[serde(default)]
    auto_print: bool,
    #[serde(default)]
    payload_ext: String,
    #[serde(default)]
    printer_id: String,
    #[serde(default)]
    printer_name: String,
    printer_ip: String,
    #[serde(default = "default_raw_port")]
    raw_port: u16,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    project_tag: Option<String>,
    #[serde(default)]
    paper_label: String,
    #[serde(default)]
    engine_label: String,
    #[serde(default)]
    summary: String,
    #[serde(default = "default_copies")]
    copies: u32,
}

#[derive(Debug, Deserialize)]
struct SseQuery {
    #[serde(default)]
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ProxySnmpQuery {
    ip: String,
    #[serde(default = "default_community")]
    community: String,
}

#[derive(Debug, Deserialize)]
struct ProxyDiscoverQuery {
    #[serde(default)]
    subnet: Option<String>,
    #[serde(default = "default_community")]
    community: String,
}

#[derive(Debug, Deserialize)]
struct LoginReq {
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct BootstrapReq {
    username: String,
    #[serde(default)]
    display_name: String,
    password: String,
    #[serde(default)]
    avatar_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateUserReq {
    username: String,
    #[serde(default)]
    display_name: String,
    password: String,
    role: Role,
    #[serde(default)]
    avatar_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RegisterReq {
    username: String,
    #[serde(default)]
    display_name: String,
    password: String,
    #[serde(default)]
    avatar_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApproveUserReq {
    #[serde(default)]
    role: Option<Role>,
}

#[derive(Debug, Deserialize)]
struct UpdateRoleReq {
    role: Role,
}

#[derive(Debug, Deserialize)]
struct UpdateAvatarReq {
    #[serde(default)]
    avatar_data_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateProfileReq {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChangePasswordReq {
    current_password: String,
    new_password: String,
}

#[derive(Debug, Deserialize)]
struct ResetPasswordReq {
    #[serde(default)]
    new_password: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CreateWebhookReq {
    url: String,
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    events: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct AccountingQuery {
    from: Option<u64>,
    to: Option<u64>,
    user: Option<String>,
    project: Option<String>,
}

fn default_raw_port() -> u16 { 9100 }
fn default_copies() -> u32 { 1 }
fn default_community() -> String { "public".to_string() }

type ApiErr = (StatusCode, String);

fn forbidden(msg: &str) -> ApiErr {
    (StatusCode::FORBIDDEN, msg.to_string())
}

fn health_with_mode(state: &AppState) -> SpoolHealth {
    let mut h = state.store.health();
    h.auth_mode = state.auth.auth_mode().to_string();
    h
}

async fn stream_body_to_file(body: Body, dest: &Path, max_bytes: u64) -> Result<u64, ApiErr> {
    let mut file = File::create(dest).await.map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("errore creazione file su disco: {e}"))
    })?;
    let mut stream = body.into_data_stream();
    let mut total: u64 = 0;

    while let Some(chunk_res) = stream.next().await {
        let chunk = match chunk_res {
            Ok(c) => c,
            Err(e) => {
                drop(file);
                let _ = tokio::fs::remove_file(dest).await;
                return Err((StatusCode::BAD_REQUEST, format!("errore stream upload: {e}")));
            }
        };
        total += chunk.len() as u64;
        if total > max_bytes {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                format!("file oltre il limite di {} MB", max_bytes / (1024 * 1024)),
            ));
        }
        if let Err(e) = file.write_all(&chunk).await {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("errore scrittura disco: {e}")));
        }
    }

    if let Err(e) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(dest).await;
        return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("errore flush su disco: {e}")));
    }
    Ok(total)
}

// ============================================================================
// Auth & Gestione Utenti (RBAC)
// ============================================================================

async fn auth_me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    Ok(Json(serde_json::json!({
        "auth_mode": state.auth.auth_mode(),
        "user": ctx,
    })))
}

async fn auth_bootstrap(
    State(state): State<AppState>,
    Json(req): Json<BootstrapReq>,
) -> Result<Json<Value>, ApiErr> {
    if state.auth.has_users() {
        return Err((
            StatusCode::CONFLICT,
            "Bootstrap già completato: esistono già utenti registrati.".to_string(),
        ));
    }
    let user = state
        .auth
        .create_user(&req.username, &req.display_name, &req.password, Role::Admin, req.avatar_data_url)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let (token, _) = state
        .auth
        .login(&req.username, &req.password)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "token": token, "user": user })))
}

async fn auth_login(
    State(state): State<AppState>,
    Json(req): Json<LoginReq>,
) -> Result<Json<Value>, ApiErr> {
    let (token, user) = state
        .auth
        .login(&req.username, &req.password)
        .map_err(|e| (StatusCode::UNAUTHORIZED, e.to_string()))?;
    Ok(Json(serde_json::json!({ "token": token, "user": user })))
}

async fn auth_logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiErr> {
    if let Some(tok) = extract_token(&headers, None) {
        let _ = state.auth.logout_token(tok);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn auth_register(
    State(state): State<AppState>,
    Json(req): Json<RegisterReq>,
) -> Result<Json<PublicUser>, ApiErr> {
    let user = state
        .auth
        .register_pending_user(
            &req.username,
            &req.display_name,
            &req.password,
            req.avatar_data_url,
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(user))
}

async fn update_my_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateAvatarReq>,
) -> Result<Json<PublicUser>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let Some(uid) = ctx.user_id else {
        return Err((StatusCode::BAD_REQUEST, "Avatar disponibile solo per account utente.".to_string()));
    };
    let updated = state
        .auth
        .update_avatar(&uid, req.avatar_data_url)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn update_my_profile(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<UpdateProfileReq>,
) -> Result<Json<PublicUser>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let Some(uid) = ctx.user_id else {
        return Err((StatusCode::BAD_REQUEST, "Profilo modificabile solo per account utente.".to_string()));
    };
    let updated = state
        .auth
        .update_profile(&uid, req.username.as_deref(), req.display_name.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn change_my_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordReq>,
) -> Result<StatusCode, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let Some(uid) = ctx.user_id else {
        return Err((StatusCode::BAD_REQUEST, "Cambio password disponibile solo per account utente.".to_string()));
    };
    let current_tok = extract_token(&headers, None);
    state
        .auth
        .change_password(&uid, &req.current_password, &req.new_password, current_tok)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn admin_reset_user_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    body: Option<Json<ResetPasswordReq>>,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può reimpostare la password di un utente."));
    }
    let desired = body.and_then(|b| b.0.new_password);
    let temp_password = state
        .auth
        .admin_reset_password(&id, desired.as_deref())
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(serde_json::json!({ "temporary_password": temp_password })))
}

async fn approve_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    body: Option<Json<ApproveUserReq>>,
) -> Result<Json<PublicUser>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può approvare utenti."));
    }
    let role = body.and_then(|b| b.0.role);
    let updated = state
        .auth
        .approve_user(&id, role)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn update_user_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<UpdateRoleReq>,
) -> Result<Json<PublicUser>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può modificare i ruoli."));
    }
    let updated = state
        .auth
        .update_user_role(&id, req.role)
        .map_err(|e| (StatusCode::CONFLICT, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<PublicUser>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può elencare gli utenti."));
    }
    Ok(Json(state.auth.list_users()))
}

async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateUserReq>,
) -> Result<Json<PublicUser>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può creare utenti."));
    }
    let user = state
        .auth
        .create_user(&req.username, &req.display_name, &req.password, req.role, req.avatar_data_url)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(user))
}

async fn delete_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può eliminare utenti."));
    }
    let removed = state
        .auth
        .delete_user(&id)
        .map_err(|e| (StatusCode::CONFLICT, e.to_string()))?;
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "utente non trovato".to_string()))
    }
}

async fn rotate_user_api_key(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let is_self = ctx.user_id.as_deref() == Some(id.as_str());
    if !ctx.is_admin() && !is_self {
        return Err(forbidden("Permessi insufficienti per rigenerare questa API key."));
    }
    let key = state
        .auth
        .rotate_api_key(&id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "utente non trovato".to_string()))?;
    Ok(Json(serde_json::json!({ "api_key": key })))
}

// ============================================================================
// Accounting & Export CSV
// ============================================================================

async fn get_accounting(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AccountingQuery>,
) -> Result<Json<AccountingReport>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let user_filter = if ctx.can_view_all_accounting() {
        q.user.as_deref()
    } else {
        Some(ctx.username.as_str())
    };
    let report = state
        .accounting
        .query(q.from, q.to, user_filter, q.project.as_deref());
    Ok(Json(report))
}

async fn export_accounting_csv(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AccountingQuery>,
) -> Result<Response, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let user_filter = if ctx.can_view_all_accounting() {
        q.user.as_deref()
    } else {
        Some(ctx.username.as_str())
    };
    let report = state
        .accounting
        .query(q.from, q.to, user_filter, q.project.as_deref());
    let csv = AccountingStore::to_csv(&report.entries);
    let mut resp = csv.into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"keyplate-accounting.csv\""),
    );
    Ok(resp)
}

// ============================================================================
// Health, Real-Time SSE & Proxy SNMP/Discovery
// ============================================================================

async fn get_health(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SpoolHealth>, ApiErr> {
    let _ = state.auth.authenticate(&headers, None)?;
    Ok(Json(health_with_mode(&state)))
}

async fn check_system_update(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<updater::SpoolerUpdateStatus>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let status = updater::check_update(ctx.is_admin())
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(status))
}

async fn apply_system_update(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<updater::SpoolerUpdateApplyResult>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può aggiornare il server Spooler."));
    }
    let (res, exe_path) = updater::download_and_replace_binary(false, state.ui_dir.as_deref())
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    updater::spawn_clean_restart(exe_path);
    Ok(Json(res))
}

async fn events_sse(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SseQuery>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, q.token.as_deref())?;
    let rx = state.store.subscribe_events();
    let stream = futures_util::stream::unfold(
        (state, ctx, rx, false),
        |(state, ctx, mut rx, sent_initial)| async move {
            let make_snapshot = |st: &AppState, c: &AuthContext| {
                let jobs: Vec<SpoolJob> = st
                    .store
                    .list_jobs()
                    .into_iter()
                    .filter(|j| c.can_view_job(j))
                    .collect();
                let payload = serde_json::json!({
                    "health": health_with_mode(st),
                    "jobs": jobs,
                });
                Event::default().event("snapshot").data(payload.to_string())
            };

            if !sent_initial {
                let ev = make_snapshot(&state, &ctx);
                return Some((Ok::<Event, Infallible>(ev), (state, ctx, rx, true)));
            }

            match rx.recv().await {
                Ok(SpoolEvent::JobsChanged) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    let ev = make_snapshot(&state, &ctx);
                    Some((Ok::<Event, Infallible>(ev), (state, ctx, rx, true)))
                }
                Ok(SpoolEvent::JobProgress { id, bytes_sent }) => {
                    let payload = serde_json::json!({ "id": id, "bytes_sent": bytes_sent });
                    let ev = Event::default().event("progress").data(payload.to_string());
                    Some((Ok::<Event, Infallible>(ev), (state, ctx, rx, true)))
                }
                Err(broadcast::error::RecvError::Closed) => None,
            }
        },
    );

    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).text("ping")))
}

async fn proxy_snmp_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ProxySnmpQuery>,
) -> Result<Json<keyplate_net::PrinterTelemetry>, ApiErr> {
    let _ = state.auth.authenticate(&headers, None)?;
    let ip = q.ip.trim();
    if ip.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "parametro ip obbligatorio".to_string()));
    }
    let community = if q.community.trim().is_empty() { "public" } else { q.community.trim() };
    let telemetry = keyplate_net::fetch_printer_telemetry(ip, community, Duration::from_secs(4))
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(telemetry))
}

async fn proxy_discover_printers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ProxyDiscoverQuery>,
) -> Result<Json<Vec<keyplate_net::DiscoveredPrinter>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_print() {
        return Err(forbidden("Solo Operator/Admin possono eseguire la discovery LAN."));
    }
    let community = if q.community.trim().is_empty() { "public" } else { q.community.trim() };
    let found = keyplate_net::discover_printers(
        q.subnet.as_deref().filter(|s| !s.trim().is_empty()),
        community,
    )
    .await
    .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(found))
}

// ============================================================================
// Job Queue CRUD (con enforcement RBAC)
// ============================================================================

async fn list_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<SpoolJob>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let jobs = state
        .store
        .list_jobs()
        .into_iter()
        .filter(|j| ctx.can_view_job(j))
        .collect();
    Ok(Json(jobs))
}

async fn get_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let job = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !ctx.can_view_job(&job) {
        return Err(forbidden("Non hai accesso a questo job."));
    }
    Ok(Json(job))
}

async fn upload_hold_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<UploadQuery>,
    body: Body,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_upload_hold() {
        return Err(forbidden("Il tuo ruolo è in sola lettura."));
    }

    let id = Uuid::new_v4().to_string();
    let (file_name, source_ext) = sanitize_file_name(&q.file_name);
    let dest = state.store.source_path(&id, &source_ext);
    let source_bytes = stream_body_to_file(body, &dest, state.max_upload_bytes).await?;
    if source_bytes == 0 {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err((StatusCode::BAD_REQUEST, "file vuoto".to_string()));
    }

    let now = unix_now();
    let job = SpoolJob {
        id,
        file_name,
        source_ext,
        status: SpoolJobStatus::Hold,
        printer_id: q.printer_id,
        printer_name: if q.printer_name.is_empty() { "Stampante".to_string() } else { q.printer_name },
        printer_ip: q.printer_ip,
        raw_port: q.raw_port,
        origin: if q.origin.is_empty() { ctx.display_name.clone() } else { q.origin },
        owner_user: Some(ctx.username),
        project_tag: q.project_tag.filter(|s| !s.trim().is_empty()),
        paper_label: q.paper_label,
        engine_label: q.engine_label,
        summary: if q.summary.is_empty() {
            "In attesa di configurazione Prepress".to_string()
        } else {
            q.summary
        },
        copies: q.copies.max(1),
        source_bytes,
        payload_bytes: 0,
        payload_ext: None,
        bytes_sent: 0,
        has_source: true,
        has_payload: false,
        settings_json: None,
        created_at: now,
        updated_at: now,
        queued_at: None,
        printed_at: None,
        print_count: 0,
        last_error: None,
    };

    let saved = state
        .store
        .insert_job(job)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(saved))
}

async fn upload_multipart_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<Vec<SpoolJob>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_upload_hold() {
        return Err(forbidden("Il tuo ruolo è in sola lettura."));
    }

    let mut origin = String::from("Mobile");
    let mut paper_label = String::new();
    let mut summary = String::new();
    let mut project_tag: Option<String> = None;
    let mut printer_name = String::from("Stampante");
    let mut copies: u32 = 1;
    let mut created_ids: Vec<String> = Vec::new();

    while let Some(mut field) = multipart.next_field().await.map_err(|e| {
        (StatusCode::BAD_REQUEST, format!("errore lettura multipart: {e}"))
    })? {
        let field_name = field.name().unwrap_or("").to_string();
        let raw_file_name = field.file_name().map(str::to_string);

        if raw_file_name.is_none()
            && matches!(
                field_name.as_str(),
                "origin" | "paper_label" | "summary" | "printer_name" | "copies" | "project_tag"
            )
        {
            let val = field.text().await.unwrap_or_default().trim().to_string();
            match field_name.as_str() {
                "origin" if !val.is_empty() => origin = val,
                "paper_label" => paper_label = val,
                "summary" => summary = val,
                "project_tag" if !val.is_empty() => project_tag = Some(val),
                "printer_name" if !val.is_empty() => printer_name = val,
                "copies" => {
                    if let Ok(n) = val.parse::<u32>() {
                        copies = n.max(1);
                    }
                }
                _ => {}
            }
            continue;
        }

        let fallback_name = match field.content_type() {
            Some(ct) if ct.contains("png") => "condiviso.png",
            Some(ct) if ct.contains("jpeg") || ct.contains("jpg") => "condiviso.jpg",
            Some(ct) if ct.contains("webp") => "condiviso.webp",
            Some(ct) if ct.contains("tiff") => "condiviso.tiff",
            _ => "condiviso.pdf",
        };
        let (file_name, source_ext) =
            sanitize_file_name(raw_file_name.as_deref().unwrap_or(fallback_name));
        let id = Uuid::new_v4().to_string();
        let dest = state.store.source_path(&id, &source_ext);

        let mut file = File::create(&dest).await.map_err(|e| {
            (StatusCode::INTERNAL_SERVER_ERROR, format!("errore creazione file su disco: {e}"))
        })?;
        let mut total: u64 = 0;

        while let Some(chunk) = field.chunk().await.map_err(|e| {
            let _ = std::fs::remove_file(&dest);
            (StatusCode::BAD_REQUEST, format!("errore stream file: {e}"))
        })? {
            total += chunk.len() as u64;
            if total > state.max_upload_bytes {
                drop(file);
                let _ = tokio::fs::remove_file(&dest).await;
                return Err((
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!("file oltre il limite di {} MB", state.max_upload_bytes / (1024 * 1024)),
                ));
            }
            if let Err(e) = file.write_all(&chunk).await {
                drop(file);
                let _ = tokio::fs::remove_file(&dest).await;
                return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("errore scrittura disco: {e}")));
            }
        }
        if let Err(e) = file.flush().await {
            drop(file);
            let _ = tokio::fs::remove_file(&dest).await;
            return Err((StatusCode::INTERNAL_SERVER_ERROR, format!("errore flush disco: {e}")));
        }
        drop(file);

        if total == 0 {
            let _ = tokio::fs::remove_file(&dest).await;
            continue;
        }

        let now = unix_now();
        let job = SpoolJob {
            id: id.clone(),
            file_name,
            source_ext,
            status: SpoolJobStatus::Hold,
            printer_id: String::new(),
            printer_name: printer_name.clone(),
            printer_ip: String::new(),
            raw_port: 9100,
            origin: origin.clone(),
            owner_user: Some(ctx.username.clone()),
            project_tag: project_tag.clone(),
            paper_label: paper_label.clone(),
            engine_label: String::new(),
            summary: if summary.is_empty() {
                "Inviato da Mobile · pronto per Prepress".to_string()
            } else {
                summary.clone()
            },
            copies,
            source_bytes: total,
            payload_bytes: 0,
            payload_ext: None,
            bytes_sent: 0,
            has_source: true,
            has_payload: false,
            settings_json: None,
            created_at: now,
            updated_at: now,
            queued_at: None,
            printed_at: None,
            print_count: 0,
            last_error: None,
        };

        state
            .store
            .insert_job(job)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        created_ids.push(id);
    }

    if created_ids.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "nessun file valido ricevuto".to_string()));
    }

    let mut out = Vec::with_capacity(created_ids.len());
    for id in &created_ids {
        if let Ok(Some(updated)) = state.store.update_job(id, |j| {
            j.origin = origin.clone();
            j.paper_label = paper_label.clone();
            j.printer_name = printer_name.clone();
            j.project_tag = project_tag.clone();
            j.copies = copies;
            if !summary.is_empty() {
                j.summary = summary.clone();
            }
        }) {
            out.push(updated);
        }
    }
    Ok(Json(out))
}

async fn download_source(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Response, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let job = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !ctx.can_view_job(&job) {
        return Err(forbidden("Non hai accesso a questo sorgente."));
    }
    if !job.has_source {
        return Err((StatusCode::NOT_FOUND, "nessun file sorgente associato".to_string()));
    }

    let path = state.store.source_path(&job.id, &job.source_ext);
    let file = File::open(&path)
        .await
        .map_err(|e| (StatusCode::NOT_FOUND, format!("file sorgente mancante: {e}")))?;

    let body = Body::from_stream(ReaderStream::new(file));
    let safe_hdr = job.file_name.replace(['"', '\r', '\n'], "_");
    let mut resp = body.into_response();
    let hdrs = resp.headers_mut();
    hdrs.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{safe_hdr}\"")) {
        hdrs.insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(resp)
}

async fn upload_payload(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<PayloadQuery>,
    body: Body,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let existing = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !ctx.can_modify_job(&existing) {
        return Err(forbidden("Permessi insufficienti per modificare questo job."));
    }
    if q.auto_print && !ctx.can_print() {
        return Err(forbidden("Il ruolo Submitter può salvare in Processed/Hold, non avviare la stampa."));
    }
    if existing.status == SpoolJobStatus::Printing {
        return Err((StatusCode::CONFLICT, "job attualmente in trasferimento".to_string()));
    }

    let dest = state.store.payload_path(&id);
    let payload_bytes = stream_body_to_file(body, &dest, state.max_upload_bytes).await?;
    if payload_bytes == 0 {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err((StatusCode::BAD_REQUEST, "stream di stampa vuoto".to_string()));
    }

    let now = unix_now();
    let ext = if q.payload_ext.is_empty() { "ps".to_string() } else { q.payload_ext };

    let updated = state
        .store
        .update_job(&id, |j| {
            j.has_payload = true;
            j.payload_bytes = payload_bytes;
            j.payload_ext = Some(ext);
            j.bytes_sent = 0;
            j.last_error = None;
            if let Some(v) = q.printer_id.filter(|s| !s.is_empty()) { j.printer_id = v; }
            if let Some(v) = q.printer_name.filter(|s| !s.is_empty()) { j.printer_name = v; }
            if let Some(v) = q.printer_ip.filter(|s| !s.is_empty()) { j.printer_ip = v; }
            if let Some(p) = q.raw_port { j.raw_port = p; }
            if let Some(v) = q.paper_label.filter(|s| !s.is_empty()) { j.paper_label = v; }
            if let Some(v) = q.engine_label.filter(|s| !s.is_empty()) { j.engine_label = v; }
            if let Some(v) = q.summary.filter(|s| !s.is_empty()) { j.summary = v; }
            if let Some(v) = q.project_tag.filter(|s| !s.trim().is_empty()) { j.project_tag = Some(v); }
            if let Some(c) = q.copies { j.copies = c.max(1); }
            if q.auto_print {
                j.status = SpoolJobStatus::Queued;
                j.queued_at = Some(now);
            } else {
                j.status = SpoolJobStatus::Processed;
            }
        })
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;

    Ok(Json(updated))
}

async fn submit_direct_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SubmitDirectQuery>,
    body: Body,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_upload_hold() {
        return Err(forbidden("Il tuo ruolo è in sola lettura."));
    }
    if q.auto_print && !ctx.can_print() {
        return Err(forbidden("Solo Operator o Admin possono inviare direttamente in stampa."));
    }
    if q.printer_ip.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "printer_ip obbligatorio".to_string()));
    }

    let id = Uuid::new_v4().to_string();
    let (file_name, source_ext) = sanitize_file_name(&q.file_name);
    let dest = state.store.payload_path(&id);
    let payload_bytes = stream_body_to_file(body, &dest, state.max_upload_bytes).await?;
    if payload_bytes == 0 {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err((StatusCode::BAD_REQUEST, "stream di stampa vuoto".to_string()));
    }

    let now = unix_now();
    let status = if q.auto_print { SpoolJobStatus::Queued } else { SpoolJobStatus::Processed };

    let job = SpoolJob {
        id,
        file_name,
        source_ext,
        status,
        printer_id: q.printer_id,
        printer_name: if q.printer_name.is_empty() { "Stampante".to_string() } else { q.printer_name },
        printer_ip: q.printer_ip.trim().to_string(),
        raw_port: q.raw_port,
        origin: if q.origin.is_empty() { ctx.display_name.clone() } else { q.origin },
        owner_user: Some(ctx.username),
        project_tag: q.project_tag.filter(|s| !s.trim().is_empty()),
        paper_label: q.paper_label,
        engine_label: q.engine_label,
        summary: q.summary,
        copies: q.copies.max(1),
        source_bytes: 0,
        payload_bytes,
        payload_ext: Some(if q.payload_ext.is_empty() { "ps".to_string() } else { q.payload_ext }),
        bytes_sent: 0,
        has_source: false,
        has_payload: true,
        settings_json: None,
        created_at: now,
        updated_at: now,
        queued_at: if q.auto_print { Some(now) } else { None },
        printed_at: None,
        print_count: 0,
        last_error: None,
    };

    let saved = state
        .store
        .insert_job(job)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(saved))
}

async fn queue_job_for_print(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_print() {
        return Err(forbidden("Solo Operator o Admin possono avviare la stampa fisica."));
    }
    let existing = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !existing.has_payload {
        return Err((StatusCode::BAD_REQUEST, "job non ancora elaborato in Prepress".to_string()));
    }
    if existing.printer_ip.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "IP stampante non configurato sul job".to_string()));
    }
    if existing.status == SpoolJobStatus::Printing {
        return Ok(Json(existing));
    }

    let now = unix_now();
    let updated = state
        .store
        .update_job(&id, |j| {
            j.status = SpoolJobStatus::Queued;
            j.queued_at = Some(now);
            j.last_error = None;
        })
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn hold_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<SpoolJob>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let existing = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !ctx.can_modify_job(&existing) {
        return Err(forbidden("Permessi insufficienti per spostare questo job in Hold."));
    }
    if existing.status == SpoolJobStatus::Printing {
        return Err((StatusCode::CONFLICT, "job già in trasferimento TCP".to_string()));
    }

    let updated = state
        .store
        .update_job(&id, |j| {
            j.status = if j.has_payload { SpoolJobStatus::Processed } else { SpoolJobStatus::Hold };
            j.queued_at = None;
        })
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    Ok(Json(updated))
}

async fn delete_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let existing = state
        .store
        .get_job(&id)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "job non trovato".to_string()))?;
    if !ctx.can_modify_job(&existing) {
        return Err(forbidden("Permessi insufficienti per eliminare questo job."));
    }
    let deleted = state
        .store
        .delete_job(&id)
        .map_err(|e| (StatusCode::CONFLICT, e.to_string()))?;
    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "job non trovato".to_string()))
    }
}

async fn clear_printed(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.can_print() {
        return Err(forbidden("Solo Operator o Admin possono svuotare i lavori completati."));
    }
    let count = state
        .store
        .clear_printed()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "removed": count })))
}

async fn get_openapi_json() -> Json<Value> {
    Json(openapi::build_openapi_spec())
}

async fn list_webhooks(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<PublicWebhook>>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può gestire i webhook."));
    }
    Ok(Json(state.webhooks.list()))
}

async fn create_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateWebhookReq>,
) -> Result<Json<PublicWebhook>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può registrare webhook."));
    }
    let created = state
        .webhooks
        .add(&req.url, req.secret, req.events)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(Json(created))
}

async fn delete_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<StatusCode, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può eliminare webhook."));
    }
    let removed = state
        .webhooks
        .remove(&id)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if removed {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "webhook non trovato".to_string()))
    }
}

async fn test_webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    if !ctx.is_admin() {
        return Err(forbidden("Solo un Admin può testare webhook."));
    }
    let status = state
        .webhooks
        .test_endpoint(&id)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    Ok(Json(serde_json::json!({ "ok": true, "status": status })))
}

async fn share_target_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    multipart: Multipart,
) -> Response {
    match upload_multipart_jobs(State(state), headers, multipart).await {
        Ok(_) => axum::response::Redirect::to("/?shared=1").into_response(),
        Err((StatusCode::UNAUTHORIZED, _)) => axum::response::Redirect::to("/?shared=auth").into_response(),
        Err((_, msg)) => (StatusCode::BAD_REQUEST, msg).into_response(),
    }
}

async fn ipp_virtual_printer_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    ipp_server::handle_ipp_http(
        &state.ipp,
        &state.store,
        &state.auth,
        state.ipp_require_auth,
        &headers,
        body,
        state.max_upload_bytes,
    )
    .await
}

async fn rpc_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumPath(cmd): AxumPath<String>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, ApiErr> {
    let ctx = state.auth.authenticate(&headers, None)?;
    let args = body.map(|b| b.0).unwrap_or_else(|| serde_json::json!({}));

    match cmd.as_str() {
        "get_printer_status" => {
            let ip = args
                .get("ip")
                .and_then(|v| v.as_str())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "ip mancante".to_string()))?;
            let community = args.get("community").and_then(|v| v.as_str()).unwrap_or("public");
            let tel = keyplate_net::fetch_printer_telemetry(ip, community, Duration::from_secs(4))
                .await
                .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
            Ok(serde_json::to_value(tel)
                .map(Json)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?)
        }
        "spooler_health" => Ok(serde_json::to_value(health_with_mode(&state))
            .map(Json)
            .unwrap_or_else(|e| Json(serde_json::json!({ "error": e.to_string() })))),
        "spooler_list_jobs" => {
            let jobs: Vec<SpoolJob> = state
                .store
                .list_jobs()
                .into_iter()
                .filter(|j| ctx.can_view_job(j))
                .collect();
            Ok(serde_json::to_value(jobs)
                .map(Json)
                .unwrap_or_else(|e| Json(serde_json::json!({ "error": e.to_string() }))))
        }
        "spooler_clear_printed" => clear_printed(State(state), headers).await,
        "spooler_print_job" => {
            let id = args
                .get("jobId")
                .or_else(|| args.get("job_id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "jobId mancante".to_string()))?;
            let job = queue_job_for_print(State(state), headers, AxumPath(id.to_string())).await?.0;
            Ok(serde_json::to_value(job)
                .map(Json)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?)
        }
        "spooler_hold_job" => {
            let id = args
                .get("jobId")
                .or_else(|| args.get("job_id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "jobId mancante".to_string()))?;
            let job = hold_job(State(state), headers, AxumPath(id.to_string())).await?.0;
            Ok(serde_json::to_value(job)
                .map(Json)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?)
        }
        "spooler_delete_job" => {
            let id = args
                .get("jobId")
                .or_else(|| args.get("job_id"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| (StatusCode::BAD_REQUEST, "jobId mancante".to_string()))?;
            let _ = delete_job(State(state), headers, AxumPath(id.to_string())).await?;
            Ok(Json(Value::Null))
        }
        _ => Err((
            StatusCode::NOT_IMPLEMENTED,
            format!("Comando RPC '{cmd}' non ancora esposto sullo spooler."),
        )),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "keyplate_spooler=info".into()),
        )
        .init();

    let cli = Cli::parse();
    if cli.check_update {
        let st = updater::check_update(true).await?;
        println!("Keyplate Spooler v{} ({})", st.current_version, st.target_platform);
        match st.latest_version.as_deref() {
            Some(latest) if st.update_available => {
                println!("Aggiornamento disponibile: {latest}");
                if let Some(asset) = st.asset_name.as_deref() {
                    println!("Pacchetto: {asset} ({:.1} MB)", st.asset_size as f64 / (1024.0 * 1024.0));
                }
                if let Some(reason) = st.cannot_update_reason.as_deref() {
                    println!("Nota: {reason}");
                } else {
                    println!("Esegui `keyplate-spooler --self-update` per aggiornare.");
                }
            }
            Some(latest) => println!("Gia' aggiornato (ultima release: {latest})."),
            None => println!("Nessuna release trovata su GitHub."),
        }
        return Ok(());
    }
    let resolved_ui_dir = cli.ui_dir.clone().or_else(|| {
        let candidate = cli.data_dir.join("ui-dist");
        candidate.is_dir().then_some(candidate)
    });

    if cli.self_update {
        let (res, _) = updater::download_and_replace_binary(false, resolved_ui_dir.as_deref()).await?;
        println!(
            "Aggiornato: v{} -> {} ({}, sha256_verified={}, ui_updated={}). Riavvia il servizio se attivo.",
            res.previous_version, res.updated_to, res.asset_name, res.sha256_verified, res.ui_updated
        );
        return Ok(());
    }

    let auth = AuthStore::open(cli.data_dir.clone(), cli.token)?;
    if let Some(target_user) = cli.reset_password.as_deref() {
        let new_pass = cli.new_password.as_deref().ok_or_else(|| {
            anyhow::anyhow!("specifica anche --new-password <PASSWORD> (min. 6 caratteri)")
        })?;
        auth.cli_reset_password_by_username(target_user, new_pass)?;
        println!(
            "Password reimpostata per '@{target_user}'. Tutte le sessioni precedenti sono state revocate."
        );
        return Ok(());
    }
    let store = SpoolStore::open(cli.data_dir.clone())?;
    let accounting = AccountingStore::open(cli.data_dir.clone())?;

    if let (Some(user), Some(pass)) = (cli.admin_user.as_deref(), cli.admin_password.as_deref())
        && auth.ensure_bootstrap_admin(user, pass)?
    {
        info!(username = %user, "Creato utente Admin iniziale (modalità multiutente attiva)");
    }

    let max_upload_bytes = cli.max_upload_mb.max(16) * 1024 * 1024;

    let worker_store = store.clone();
    let worker_acct = accounting.clone();
    tokio::spawn(async move {
        worker::run_print_worker(worker_store, worker_acct).await;
    });

    let hot_folder_dir = cli.hot_folder.unwrap_or_else(|| cli.data_dir.join("hotfolder"));
    let hf_store = store.clone();
    tokio::spawn(async move {
        hotfolder::run_hot_folder_watcher(hf_store, hot_folder_dir, max_upload_bytes).await;
    });

    let webhooks = WebhookStore::open(cli.data_dir.clone(), cli.webhook_url)?;
    let wh_store = webhooks.clone();
    let wh_rx = store.subscribe_webhooks();
    tokio::spawn(async move {
        webhooks::run_webhook_worker(wh_store, wh_rx).await;
    });

    let ipp = IppVirtualPrinter::new(cli.ipp_name.clone());
    if !cli.no_mdns
        && let Some(lan_ip) = mdns::detect_lan_ipv4(cli.bind)
    {
        let mdns_cfg = mdns::MdnsConfig {
            instance_name: ipp.printer_name().to_string(),
            host_label: cli.mdns_host.unwrap_or_else(mdns::default_host_label),
            ipv4: lan_ip,
            port: cli.bind.port(),
            uuid: mdns::load_or_create_persistent_uuid(&cli.data_dir),
        };
        tokio::spawn(async move {
            mdns::run_mdns_responder(mdns_cfg).await;
        });
    }
    let state = AppState {
        store,
        auth: auth.clone(),
        accounting,
        ipp,
        webhooks,
        max_upload_bytes,
        ipp_require_auth: cli.ipp_require_auth,
        ui_dir: resolved_ui_dir.clone(),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let mut app = Router::new()
        .route("/ipp/print", post(ipp_virtual_printer_handler))
        .route("/ipp/printer", post(ipp_virtual_printer_handler))
        .route("/ipp", post(ipp_virtual_printer_handler))
        .route("/share-target", post(share_target_handler))
        .route("/manifest.webmanifest", get(mobile_ui::serve_manifest))
        .route("/icon-mobile.png", get(mobile_ui::serve_icon))
        .route("/api/health", get(get_health))
        .route("/api/system/update", get(check_system_update))
        .route("/api/system/update/apply", post(apply_system_update))
        .route("/api/openapi.json", get(get_openapi_json))
        .route("/api/webhooks", get(list_webhooks).post(create_webhook))
        .route("/api/webhooks/{id}", delete(delete_webhook))
        .route("/api/webhooks/{id}/test", post(test_webhook))
        .route("/api/events", get(events_sse))
        .route("/api/auth/me", get(auth_me))
        .route("/api/auth/bootstrap", post(auth_bootstrap))
        .route("/api/auth/login", post(auth_login))
        .route("/api/auth/register", post(auth_register))
        .route("/api/auth/avatar", put(update_my_avatar))
        .route("/api/auth/profile", put(update_my_profile))
        .route("/api/auth/password", put(change_my_password))
        .route("/api/auth/logout", post(auth_logout))
        .route("/api/users", get(list_users).post(create_user))
        .route("/api/users/{id}", delete(delete_user))
        .route("/api/users/{id}/approve", post(approve_user))
        .route("/api/users/{id}/role", patch(update_user_role))
        .route("/api/users/{id}/reset-password", post(admin_reset_user_password))
        .route("/api/users/{id}/api-key", post(rotate_user_api_key))
        .route("/api/accounting", get(get_accounting))
        .route("/api/accounting/export.csv", get(export_accounting_csv))
        .route("/api/proxy/snmp", get(proxy_snmp_status))
        .route("/api/proxy/discover", get(proxy_discover_printers))
        .route("/api/rpc/{cmd}", post(rpc_handler))
        .route("/api/jobs", get(list_jobs))
        .route("/api/jobs/upload", post(upload_hold_job))
        .route("/api/jobs/upload-multipart", post(upload_multipart_jobs))
        .route("/api/jobs/submit-direct", post(submit_direct_job))
        .route("/api/jobs/clear-printed", post(clear_printed))
        .route("/api/jobs/{id}", get(get_job).delete(delete_job))
        .route("/api/jobs/{id}/source", get(download_source))
        .route("/api/jobs/{id}/payload", post(upload_payload))
        .route("/api/jobs/{id}/print", post(queue_job_for_print))
        .route("/api/jobs/{id}/hold", post(hold_job))
        .layer(DefaultBodyLimit::disable())
        .layer(cors)
        .with_state(state);

    let resolved_ui_dir = cli.ui_dir.or_else(|| {
        let candidate = cli.data_dir.join("ui-dist");
        candidate.is_dir().then_some(candidate)
    });

    if let Some(ui_dir) = resolved_ui_dir.filter(|p| p.join("index.html").is_file()) {
        let index_file = ui_dir.join("index.html");
        let serve_ui = ServeDir::new(&ui_dir).not_found_service(ServeFile::new(index_file));
        info!(ui_dir = %ui_dir.display(), "UI statica Keyplate abilitata");
        app = app.fallback_service(serve_ui);
    } else {
        app = app.route("/", get(mobile_ui::serve_index));
    }

    let listener = tokio::net::TcpListener::bind(cli.bind).await?;
    info!(
        bind = %cli.bind,
        auth_mode = auth.auth_mode(),
        data_dir = %cli.data_dir.display(),
        "Keyplate Spooler in ascolto"
    );
    axum::serve(listener, app).await?;
    Ok(())
}