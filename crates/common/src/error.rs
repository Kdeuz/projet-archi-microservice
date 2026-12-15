//! Erreurs `application/problem+json` (RFC 9457) avec un champ `code` stable.

use axum::{
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Map, Value, json};

/// Codes d'erreur du contrat (`contract.yaml`, `errors.codes`) et leur statut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemCode {
    ValidationFailed,
    InvalidUsername,
    InvalidPassword,
    UsernameTaken,
    EmailTaken,
    InvalidCredentials,
    AccountUnverified,
    PasswordIncorrect,
    Unauthenticated,
    LinkInvalid,
    RateLimited,
    FileTooLarge,
    UnsupportedType,
    TicketInvalid,
    Forbidden,
    ExportNotReady,
    ExportUnavailable,
    NotFound,
    DmRefused,
    FriendRequestRefused,
    AlreadyFriends,
    RequestPending,
    CannotTargetSelf,
    NotAuthor,
    MessageDeleted,
    MessageTooLong,
    MessageEmpty,
    IdempotencyKeyRequired,
    MemberAddRefused,
    PermissionDenied,
    MessageRemoved,
    AlreadyMember,
    SpaceFull,
    ServerLimitReached,
    LayoutFull,
    LayoutOutdated,
    RolesFull,
    RolesOutdated,
    AlertClosed,
    OwnerCannotLeave,
    InviteExpired,
    MemberMuted,
    Banned,
    ReactionsFull,
    PinsFull,
}

impl ProblemCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ValidationFailed => "validation_failed",
            Self::InvalidUsername => "invalid_username",
            Self::InvalidPassword => "invalid_password",
            Self::UsernameTaken => "username_taken",
            Self::EmailTaken => "email_taken",
            Self::InvalidCredentials => "invalid_credentials",
            Self::AccountUnverified => "account_unverified",
            Self::PasswordIncorrect => "password_incorrect",
            Self::Unauthenticated => "unauthenticated",
            Self::LinkInvalid => "link_invalid",
            Self::RateLimited => "rate_limited",
            Self::FileTooLarge => "file_too_large",
            Self::UnsupportedType => "unsupported_type",
            Self::TicketInvalid => "ticket_invalid",
            Self::Forbidden => "forbidden",
            Self::ExportNotReady => "export_not_ready",
            Self::ExportUnavailable => "export_unavailable",
            Self::NotFound => "not_found",
            Self::DmRefused => "dm_refused",
            Self::FriendRequestRefused => "friend_request_refused",
            Self::AlreadyFriends => "already_friends",
            Self::RequestPending => "request_pending",
            Self::CannotTargetSelf => "cannot_target_self",
            Self::NotAuthor => "not_author",
            Self::MessageDeleted => "message_deleted",
            Self::MessageRemoved => "message_removed",
            Self::PermissionDenied => "permission_denied",
            Self::MessageTooLong => "message_too_long",
            Self::MessageEmpty => "message_empty",
            Self::IdempotencyKeyRequired => "idempotency_key_required",
            Self::MemberAddRefused => "member_add_refused",
            Self::AlreadyMember => "already_member",
            Self::SpaceFull => "space_full",
            Self::ServerLimitReached => "server_limit_reached",
            Self::LayoutFull => "layout_full",
            Self::LayoutOutdated => "layout_outdated",
            Self::RolesFull => "roles_full",
            Self::RolesOutdated => "roles_outdated",
            Self::AlertClosed => "alert_closed",
            Self::OwnerCannotLeave => "owner_cannot_leave",
            Self::InviteExpired => "invite_expired",
            Self::MemberMuted => "member_muted",
            Self::Banned => "banned",
            Self::ReactionsFull => "reactions_full",
            Self::PinsFull => "pins_full",
        }
    }

    pub fn status(self) -> StatusCode {
        match self {
            Self::ValidationFailed
            | Self::InvalidUsername
            | Self::InvalidPassword
            | Self::CannotTargetSelf
            | Self::MessageTooLong
            | Self::MessageEmpty => StatusCode::UNPROCESSABLE_ENTITY,
            Self::UsernameTaken
            | Self::EmailTaken
            | Self::ExportNotReady
            | Self::AlreadyFriends
            | Self::RequestPending
            | Self::MessageDeleted
            | Self::AlreadyMember
            | Self::SpaceFull
            | Self::ServerLimitReached
            | Self::LayoutFull
            | Self::LayoutOutdated
            | Self::RolesFull
            | Self::RolesOutdated
            | Self::AlertClosed
            | Self::OwnerCannotLeave
            | Self::ReactionsFull
            | Self::PinsFull
            | Self::MessageRemoved => StatusCode::CONFLICT,
            Self::InvalidCredentials | Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::AccountUnverified
            | Self::PasswordIncorrect
            | Self::TicketInvalid
            | Self::Forbidden
            | Self::DmRefused
            | Self::FriendRequestRefused
            | Self::NotAuthor
            | Self::MemberAddRefused
            | Self::PermissionDenied
            | Self::MemberMuted
            | Self::Banned => StatusCode::FORBIDDEN,
            Self::IdempotencyKeyRequired => StatusCode::BAD_REQUEST,
            Self::LinkInvalid | Self::ExportUnavailable | Self::InviteExpired => StatusCode::GONE,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::FileTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::UnsupportedType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::NotFound => StatusCode::NOT_FOUND,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::ValidationFailed => "Validation failed",
            Self::InvalidUsername => "Invalid username",
            Self::InvalidPassword => "Invalid password",
            Self::UsernameTaken => "Username taken",
            Self::EmailTaken => "Email taken",
            Self::InvalidCredentials => "Invalid credentials",
            Self::AccountUnverified => "Account unverified",
            Self::PasswordIncorrect => "Password incorrect",
            Self::Unauthenticated => "Unauthenticated",
            Self::LinkInvalid => "Link invalid",
            Self::RateLimited => "Rate limited",
            Self::FileTooLarge => "File too large",
            Self::UnsupportedType => "Unsupported type",
            Self::TicketInvalid => "Ticket invalid",
            Self::Forbidden => "Forbidden",
            Self::ExportNotReady => "Export not ready",
            Self::ExportUnavailable => "Export unavailable",
            Self::NotFound => "Not found",
            Self::DmRefused => "DM refused",
            Self::FriendRequestRefused => "Friend request refused",
            Self::AlreadyFriends => "Already friends",
            Self::RequestPending => "Request pending",
            Self::CannotTargetSelf => "Cannot target self",
            Self::NotAuthor => "Not author",
            Self::MessageDeleted => "Message deleted",
            Self::MessageRemoved => "Message removed",
            Self::PermissionDenied => "Permission denied",
            Self::MessageTooLong => "Message too long",
            Self::MessageEmpty => "Message empty",
            Self::IdempotencyKeyRequired => "Idempotency key required",
            Self::MemberAddRefused => "Member add refused",
            Self::AlreadyMember => "Already member",
            Self::SpaceFull => "Space full",
            Self::ServerLimitReached => "Server limit reached",
            Self::LayoutFull => "Layout full",
            Self::LayoutOutdated => "Layout outdated",
            Self::RolesFull => "Roles full",
            Self::RolesOutdated => "Roles outdated",
            Self::AlertClosed => "Alert closed",
            Self::OwnerCannotLeave => "Owner cannot leave",
            Self::InviteExpired => "Invite expired",
            Self::MemberMuted => "Member muted",
            Self::Banned => "Banned",
            Self::ReactionsFull => "Reactions full",
            Self::PinsFull => "Pins full",
        }
    }
}

/// Une erreur HTTP rendue en `application/problem+json`.
#[derive(Debug, Clone)]
pub struct Problem {
    code: ProblemCode,
    extra: Map<String, Value>,
    retry_after: Option<u64>,
    internal: bool,
}

impl Problem {
    pub fn new(code: ProblemCode) -> Self {
        Self {
            code,
            extra: Map::new(),
            retry_after: None,
            internal: false,
        }
    }

    /// Champ supplémentaire du corps (par exemple `can_resend`).
    pub fn with(mut self, key: &str, value: Value) -> Self {
        self.extra.insert(key.to_owned(), value);
        self
    }

    /// `errors: [{field, code}]` des erreurs de champ.
    pub fn with_field_error(self, field: &str, code: &str) -> Self {
        self.with("errors", json!([{ "field": field, "code": code }]))
    }

    /// `Retry-After`, en secondes.
    pub fn retry_after(mut self, seconds: u64) -> Self {
        self.retry_after = Some(seconds.max(1));
        self
    }

    pub fn code(&self) -> ProblemCode {
        self.code
    }

    /// Erreur interne : le détail va au journal, jamais au client.
    pub fn internal(err: impl std::fmt::Display) -> Self {
        tracing::error!(error = %err, "internal error");
        // Pas de code du contrat pour un 500 : corps `about:blank` sans `code`.
        Self {
            code: ProblemCode::Forbidden,
            extra: Map::new(),
            retry_after: None,
            internal: true,
        }
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        let (status, body) = if self.internal {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "type": "about:blank", "title": "Internal server error", "status": 500 }),
            )
        } else {
            let status = self.code.status();
            let mut body = Map::new();
            body.insert("type".into(), json!("about:blank"));
            body.insert("title".into(), json!(self.code.title()));
            body.insert("status".into(), json!(status.as_u16()));
            body.insert("code".into(), json!(self.code.as_str()));
            for (k, v) in self.extra {
                body.insert(k, v);
            }
            (status, Value::Object(body))
        };
        let mut response = (status, body.to_string()).into_response();
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        if let Some(seconds) = self.retry_after {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

impl From<ProblemCode> for Problem {
    fn from(code: ProblemCode) -> Self {
        Self::new(code)
    }
}
