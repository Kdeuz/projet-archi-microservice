//! WebSocket `/ws` : ouverture (Origin, jeton, `rpc.identity.session.check`), trames, fermeture.
//!
//! Rien n'est publié entre l'acceptation et la réponse positive de `rpc.identity.session.check` :
//! la connexion reste *en attente* dans le registre (connue des révocations seulement).

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use async_nats::Request;
use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use common::{
    Claims, Problem,
    auth::{ACCESS_COOKIE, cookie_value},
};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use uuid::Uuid;

use crate::{
    presence::{Outbound, Status},
    state::AppState,
};

pub const CHECK_SUBJECT: &str = "rpc.identity.session.check";
pub const CHECK_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_MESSAGE_SIZE: usize = 4 * 1024;

#[derive(Deserialize)]
struct CheckReply {
    active: bool,
    chosen_presence: Status,
}

#[derive(Deserialize)]
struct ClientFrame {
    #[serde(rename = "type")]
    kind: String,
    data: Option<serde_json::Value>,
}

/// `GET /ws` : `403` si `Origin` diffère de `web`, `401` si le jeton manque ou est invalide. Un
/// jeton expiré passe : la fermeture `4001` suit l'upgrade.
pub async fn upgrade(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    if origin != Some(&*state.web_origin) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let claims = match cookie_value(&headers, ACCESS_COOKIE)
        .ok_or_else(|| Problem::new(common::ProblemCode::Unauthenticated))
        .and_then(|t| state.verifier.verify_ignoring_expiry(&t))
    {
        Ok(c) => c,
        Err(problem) => return problem.into_response(),
    };
    ws.max_message_size(MAX_MESSAGE_SIZE)
        .on_upgrade(move |socket| connection(state, socket, claims))
}

async fn close_with(socket: &mut WebSocket, code: u16) {
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code,
            reason: "".into(),
        })))
        .await;
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Demande à `identity` si la session vit. `Err(())` : délai, aucun répondeur, erreur NATS ou
/// réponse illisible. Sujet hors des flux : aucun accusé JetStream, la première réponse est
/// celle d'`identity`.
async fn check_session(state: &AppState, sid: Uuid) -> Result<CheckReply, ()> {
    let request = Request::new()
        .payload(json!({ "session_id": sid }).to_string().into())
        .timeout(Some(CHECK_TIMEOUT));
    let reply = state
        .nats
        .send_request(CHECK_SUBJECT, request)
        .await
        .map_err(|_| ())?;
    serde_json::from_slice(&reply.payload).map_err(|_| ())
}

async fn connection(state: AppState, mut socket: WebSocket, claims: Claims) {
    if claims.exp < unix_now() {
        close_with(&mut socket, 4001).await;
        return;
    }
    let (user, sid, conn_id) = (claims.sub, claims.sid, Uuid::now_v7());
    let (tx, mut rx) = unbounded_channel();
    state
        .registry
        .register_pending(user, conn_id, sid, tx, Instant::now());

    let outcome = verify_open(&state, sid, &mut rx).await;
    match outcome {
        Ok(chosen) => {
            if state
                .registry
                .mark_ready(user, conn_id, chosen, Instant::now())
            {
                serve(&state, &mut socket, &mut rx, user, conn_id).await;
            } else {
                // Révoquée entre la réponse et `mark_ready` : rien n'a été publié.
                close_with(&mut socket, 4003).await;
            }
        }
        Err(code) => close_with(&mut socket, code).await,
    }
    state.registry.close(user, conn_id, Instant::now());
}

/// `Ok(état choisi)` ou le code de fermeture : `4003` (session fermée, révocation pendant
/// l'attente), `1013` (non vérifiable).
async fn verify_open(
    state: &AppState,
    sid: Uuid,
    rx: &mut UnboundedReceiver<Outbound>,
) -> Result<Status, u16> {
    let check = check_session(state, sid);
    tokio::pin!(check);
    // Un message du registre qui n'est pas une fermeture désactive la branche : `check` attend seul.
    tokio::select! {
        result = &mut check => match result {
            Ok(CheckReply { active: true, chosen_presence }) => Ok(chosen_presence),
            Ok(_) => Err(4003),
            Err(()) => Err(1013),
        },
        Some(Outbound::Close(code)) = rx.recv() => Err(code),
    }
}

async fn serve(
    state: &AppState,
    socket: &mut WebSocket,
    rx: &mut UnboundedReceiver<Outbound>,
    user: Uuid,
    conn_id: Uuid,
) {
    let mut last_typing: Option<Instant> = None;
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(Outbound::Frame(text)) => {
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
                Some(Outbound::Close(code)) => {
                    close_with(socket, code).await;
                    return;
                }
                None => return,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    // Trame inconnue ou mal formée : ignorée.
                    if let Ok(frame) = serde_json::from_str::<ClientFrame>(&text) {
                        match frame.kind.as_str() {
                            "activity" => state.registry.activity(user, conn_id, Instant::now()),
                            "typing" => typing(state, user, frame.data, &mut last_typing).await,
                            _ => {}
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | Some(Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
        }
    }
}

/// Trame `typing` : publie `gateway.typing.started` sans vérifier la conversation (AD-32). Un
/// `conversation_id` absent ou invalide, ou une trame trop proche de la dernière publiée, est
/// ignoré ; seule une trame retenue avance le délai.
async fn typing(
    state: &AppState,
    user: Uuid,
    data: Option<serde_json::Value>,
    last_typing: &mut Option<Instant>,
) {
    let Some(conversation_id) = data
        .as_ref()
        .and_then(|d| d.get("conversation_id"))
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<Uuid>().ok())
    else {
        return;
    };
    let now = Instant::now();
    if last_typing.is_some_and(|t| now.duration_since(t) < state.typing_min_interval) {
        return;
    }
    *last_typing = Some(now);
    let body = json!({ "user_id": user, "conversation_id": conversation_id });
    if let Err(error) = state
        .nats
        .publish(crate::TYPING_SUBJECT, body.to_string().into())
        .await
    {
        tracing::warn!(%error, "gateway.typing.started non publié");
    }
}
