use axum::{
    Router,
    body::Body,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use common::{
    AuthUser, Problem, ProblemCode,
    ticket::{TicketAct, TicketClaims, purpose_allowed},
};
use http_body_util::BodyExt;
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::state::AppState;

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(|| async {}))
        .route("/files", post(upload))
        .route("/files/{file_id}", get(read_file))
        .route("/avatars/{file_id}", get(read_avatar))
        .route("/space-images/{file_id}", get(read_space_image))
        .fallback(|| async { Problem::new(ProblemCode::NotFound) })
        .with_state(state)
}

#[derive(Deserialize)]
struct UploadQuery {
    ticket: Option<String>,
}

/// `POST /files?ticket=…` : lit le corps par morceaux, coupe au-delà de `max_bytes`, type réel
/// par octets magiques.
async fn upload(
    State(state): State<AppState>,
    Query(query): Query<UploadQuery>,
    request: Request,
) -> Result<Response, Problem> {
    let invalid = || Problem::new(ProblemCode::TicketInvalid);
    let ticket = query.ticket.ok_or_else(invalid)?;
    let claims = state.tickets.verify(&ticket)?;
    let TicketAct::Upload {
        purpose,
        owner_id,
        max_bytes,
        types,
    } = &claims.act
    else {
        return Err(invalid());
    };
    if !purpose_allowed(&claims.iss, purpose) {
        return Err(invalid());
    }
    let already: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM used_tickets WHERE jti = $1)")
            .bind(claims.jti)
            .fetch_one(&state.pool)
            .await
            .map_err(Problem::internal)?;
    if already {
        return Err(invalid());
    }

    let too_large = || Problem::new(ProblemCode::FileTooLarge);
    let max = *max_bytes;
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > max) {
        return Err(too_large());
    }
    let mut body = request.into_body();
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| Problem::new(ProblemCode::ValidationFailed))?;
        if let Some(data) = frame.data_ref() {
            if bytes.len() as u64 + data.len() as u64 > max {
                return Err(too_large());
            }
            bytes.extend_from_slice(data);
        }
    }

    let mime = infer::get(&bytes)
        .map(|t| t.mime_type())
        .filter(|m| types.iter().any(|t| t == m))
        .ok_or_else(|| Problem::new(ProblemCode::UnsupportedType))?;

    let file_id = Uuid::now_v7();
    tokio::fs::create_dir_all(state.files_dir.as_path())
        .await
        .map_err(Problem::internal)?;
    let path = state.files_dir.join(file_id.to_string());
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(Problem::internal)?;

    let stored = store(
        &state,
        &claims,
        purpose,
        *owner_id,
        file_id,
        mime,
        bytes.len() as i64,
    )
    .await;
    if let Err(problem) = stored {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(problem);
    }
    Ok((
        StatusCode::CREATED,
        axum::Json(json!({ "file_id": file_id })),
    )
        .into_response())
}

/// Ligne `files` et `media.file.stored` dans une même transaction. Un conflit sur l'index
/// `ticket_id` : billet déjà servi.
#[allow(clippy::too_many_arguments)]
async fn store(
    state: &AppState,
    claims: &TicketClaims,
    purpose: &str,
    owner_id: Uuid,
    file_id: Uuid,
    mime: &str,
    size: i64,
) -> Result<(), Problem> {
    let mut tx = state.pool.begin().await.map_err(Problem::internal)?;
    sqlx::query("DELETE FROM used_tickets WHERE expires_at < now()")
        .execute(&mut *tx)
        .await
        .map_err(Problem::internal)?;
    let used =
        sqlx::query("INSERT INTO used_tickets (jti, expires_at) VALUES ($1, to_timestamp($2))")
            .bind(claims.jti)
            .bind(claims.exp as f64)
            .execute(&mut *tx)
            .await;
    if let Err(error) = used {
        return Err(
            match error.as_database_error().and_then(|d| d.constraint()) {
                Some("used_tickets_pkey") => Problem::new(ProblemCode::TicketInvalid),
                _ => Problem::internal(error),
            },
        );
    }
    let inserted = sqlx::query(
        "INSERT INTO files (id, owner_id, purpose, content_type, size_bytes, ticket_id) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(file_id)
    .bind(owner_id)
    .bind(purpose)
    .bind(mime)
    .bind(size)
    .bind(claims.jti)
    .execute(&mut *tx)
    .await;
    if let Err(error) = inserted {
        let constraint = error
            .as_database_error()
            .and_then(|d| d.constraint())
            .map(str::to_owned);
        return Err(match constraint.as_deref() {
            Some("files_ticket_id_key") => Problem::new(ProblemCode::TicketInvalid),
            _ => Problem::internal(error),
        });
    }
    common::outbox::write(
        &mut tx,
        "media.file.stored",
        json!({
            "file_id": file_id,
            "owner_id": owner_id,
            "purpose": purpose,
            "ticket_id": claims.jti,
            "export_id": null,
            "size_bytes": size,
        }),
    )
    .await
    .map_err(Problem::internal)?;
    tx.commit().await.map_err(Problem::internal)
}

/// `GET /avatars/{file_id}` : jeton d'accès requis ; tout autre but que `avatar` répond `404`.
async fn read_avatar(
    state: State<AppState>,
    auth: AuthUser,
    Path(file_id): Path<Uuid>,
) -> Result<Response, Problem> {
    read_image(state, auth, file_id, &["avatar"]).await
}

/// `GET /space-images/{file_id}` : jeton d'accès requis ; tout autre but que `space_icon` ou
/// `space_background` répond `404` (AD-43).
async fn read_space_image(
    state: State<AppState>,
    auth: AuthUser,
    Path(file_id): Path<Uuid>,
) -> Result<Response, Problem> {
    read_image(state, auth, file_id, &["space_icon", "space_background"]).await
}

async fn read_image(
    State(state): State<AppState>,
    _auth: AuthUser,
    file_id: Uuid,
    purposes: &[&str],
) -> Result<Response, Problem> {
    let not_found = || Problem::new(ProblemCode::NotFound);
    let purposes: Vec<String> = purposes.iter().map(|p| (*p).to_owned()).collect();
    let row = sqlx::query("SELECT content_type FROM files WHERE id = $1 AND purpose = ANY($2)")
        .bind(file_id)
        .bind(&purposes)
        .fetch_optional(&state.pool)
        .await
        .map_err(Problem::internal)?
        .ok_or_else(not_found)?;
    let content_type: String = row.get("content_type");
    let bytes = match tokio::fs::read(state.files_dir.join(file_id.to_string())).await {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found()),
        Err(e) => return Err(Problem::internal(e)),
    };
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).map_err(Problem::internal)?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400, immutable"),
    );
    Ok(response)
}

/// `GET /files/{file_id}?ticket=…` : billet `read` pour ce fichier, servi en pièce jointe
/// (E01-REQ-37). Tout défaut du billet répond `403 ticket_invalid`.
async fn read_file(
    State(state): State<AppState>,
    Path(file_id): Path<Uuid>,
    Query(query): Query<UploadQuery>,
) -> Result<Response, Problem> {
    let invalid = || Problem::new(ProblemCode::TicketInvalid);
    let ticket = query.ticket.ok_or_else(invalid)?;
    let claims = state.tickets.verify(&ticket)?;
    match claims.act {
        TicketAct::Read { file_id: wanted } if wanted == file_id => {}
        _ => return Err(invalid()),
    }
    let not_found = || Problem::new(ProblemCode::NotFound);
    let row = sqlx::query("SELECT content_type FROM files WHERE id = $1")
        .bind(file_id)
        .fetch_optional(&state.pool)
        .await
        .map_err(Problem::internal)?
        .ok_or_else(not_found)?;
    let content_type: String = row.get("content_type");
    let bytes = match tokio::fs::read(state.files_dir.join(file_id.to_string())).await {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(not_found()),
        Err(e) => return Err(Problem::internal(e)),
    };
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).map_err(Problem::internal)?,
    );
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"export.zip\""),
    );
    Ok(response)
}
