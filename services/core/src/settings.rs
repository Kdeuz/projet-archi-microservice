//! Réglages d'un espace : nom, photo, fond, et billets d'envoi d'image (AD-39, AD-43).
//! `core` fait confiance au `file_id` reçu : il ne lit pas la base de `media`.

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
};
use common::{
    AuthUser, Problem,
    ticket::{ISSUER_CORE, PURPOSE_SPACE_BACKGROUND, PURPOSE_SPACE_ICON},
};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    conversations::{internal, not_found},
    delivery::Deliveries,
    messages::parse_body,
    spaces::{
        check_name, lock_space, member_ids, parse_space_id, push_space_updated, require_manager,
        space_json, validation,
    },
    state::AppState,
};

/// Types d'image acceptés (`contract.yaml`, `space_image_types`).
const IMAGE_TYPES: [&str; 2] = ["image/jpeg", "image/png"];

/// Absent : `None` ; présent, `null` compris : `Some`.
fn present<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

#[derive(Deserialize)]
struct UpdateBody {
    #[serde(default, deserialize_with = "present")]
    name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    icon_file_id: Option<Option<Uuid>>,
    #[serde(default, deserialize_with = "present")]
    background_file_id: Option<Option<Uuid>>,
}

/// Remplace une image ; l'ancien fichier, s'il diffère, est libéré dans la même transaction.
async fn set_image(
    tx: &mut PgConnection,
    space_id: Uuid,
    select: &'static str,
    update: &'static str,
    new: Option<Uuid>,
) -> Result<(), Problem> {
    let old: Option<Uuid> = sqlx::query_scalar(select)
        .bind(space_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    if old == new {
        return Ok(());
    }
    sqlx::query(update)
        .bind(space_id)
        .bind(new)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    if let Some(file_id) = old {
        common::outbox::write(
            tx,
            "core.file.released",
            json!({ "file_id": file_id, "owner_id": space_id }),
        )
        .await
        .map_err(internal)?;
    }
    Ok(())
}

/// Libère la photo et le fond non nuls de l'espace dans l'outbox (`core.file.released`).
pub(crate) async fn release_images(tx: &mut PgConnection, space_id: Uuid) -> Result<(), Problem> {
    let images: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT unnest(ARRAY[icon_file_id, background_file_id]) FROM spaces WHERE id = $1",
    )
    .bind(space_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(internal)?;
    for file_id in images.into_iter().flatten() {
        common::outbox::write(
            &mut *tx,
            "core.file.released",
            json!({ "file_id": file_id, "owner_id": space_id }),
        )
        .await
        .map_err(internal)?;
    }
    Ok(())
}

async fn space_kind(tx: &mut PgConnection, space_id: Uuid) -> Result<String, Problem> {
    sqlx::query_scalar("SELECT kind FROM spaces WHERE id = $1")
        .bind(space_id)
        .fetch_one(tx)
        .await
        .map_err(internal)
}

/// `PATCH /spaces/{space_id}` : admin du groupe ou propriétaire du serveur ; seuls les champs présents changent.
pub async fn update_space(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<Json<Value>, Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    require_manager(&mut tx, space_id, me).await?;
    let body: UpdateBody = parse_body(&body)?;
    let is_server = space_kind(&mut tx, space_id).await? == "server";
    if body.name.is_none() && body.icon_file_id.is_none() && body.background_file_id.is_none() {
        return Err(validation("body"));
    }
    if let Some(name) = body.name {
        if name.is_none() && is_server {
            return Err(validation("name"));
        }
        let name = check_name(name.as_deref(), state.config.space_name_max_chars)?;
        sqlx::query("UPDATE spaces SET name = $2 WHERE id = $1")
            .bind(space_id)
            .bind(&name)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    if let Some(icon) = body.icon_file_id {
        set_image(
            &mut tx,
            space_id,
            "SELECT icon_file_id FROM spaces WHERE id = $1",
            "UPDATE spaces SET icon_file_id = $2 WHERE id = $1",
            icon,
        )
        .await?;
    }
    if let Some(background) = body.background_file_id {
        set_image(
            &mut tx,
            space_id,
            "SELECT background_file_id FROM spaces WHERE id = $1",
            "UPDATE spaces SET background_file_id = $2 WHERE id = $1",
            background,
        )
        .await?;
    }
    let space = space_json(&mut tx, &[space_id], me)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    let users = member_ids(&mut tx, space_id).await?;
    let mut deliveries = Deliveries::default();
    push_space_updated(&mut tx, &mut deliveries, space_id, &users).await?;
    tx.commit().await.map_err(internal)?;
    deliveries.publish(&state.nats).await;
    Ok(Json(space))
}

#[derive(Deserialize)]
struct TicketBody {
    slot: String,
}

/// `POST /spaces/{space_id}/image-upload-tickets` : billet `upload` de la photo ou du fond.
pub async fn create_image_ticket(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(raw): Path<String>,
    body: Bytes,
) -> Result<(StatusCode, Json<Value>), Problem> {
    let me = auth.user_id;
    let space_id = parse_space_id(&raw)?;
    let mut tx = state.pool.begin().await.map_err(internal)?;
    lock_space(&mut tx, space_id, me).await?;
    require_manager(&mut tx, space_id, me).await?;
    let TicketBody { slot } = parse_body(&body)?;
    let (purpose, max_bytes) = match slot.as_str() {
        "icon" => (PURPOSE_SPACE_ICON, state.config.space_icon_max_bytes),
        "background" => (
            PURPOSE_SPACE_BACKGROUND,
            state.config.space_background_max_bytes,
        ),
        _ => return Err(validation("slot")),
    };
    let (ticket, claims) = state.ticket_signer.sign_upload(
        ISSUER_CORE,
        purpose,
        space_id,
        max_bytes,
        IMAGE_TYPES.iter().map(|t| (*t).to_owned()).collect(),
        state.config.media_upload_ticket_ttl.as_secs(),
    )?;
    let expires_at: String = sqlx::query_scalar(
        "SELECT to_char(to_timestamp($1) AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(claims.exp as f64)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ticket": ticket,
            "upload_url": format!("/api/media/files?ticket={ticket}"),
            "expires_at": expires_at,
        })),
    ))
}
