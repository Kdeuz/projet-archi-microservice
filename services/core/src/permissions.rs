//! Droits effectifs et rang d'un membre (AD-58, AD-59). Chaque route privilégiée appelle
//! `effective` ou `require` sous le verrou `spaces` qu'elle tient déjà (INV-1).

use std::collections::HashMap;

use common::{Problem, ProblemCode};
use serde_json::{Value, json};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::conversations::{internal, not_found};

/// Les neuf droits, dans l'ordre canonique.
pub const ALL: [&str; 9] = [
    "invite_members",
    "mute_members",
    "kick_members",
    "ban_members",
    "manage_messages",
    "view_audit_log",
    "manage_roles",
    "manage_webhooks",
    "mention_everyone",
];

/// Liste de droits soumise : valeur inconnue, `422 validation_failed` ; doublons ôtés ; ordre
/// canonique.
pub fn parse(values: &[String], field: &str) -> Result<Vec<String>, Problem> {
    if values.iter().any(|v| !ALL.contains(&v.as_str())) {
        return Err(Problem::new(ProblemCode::ValidationFailed).with_field_error(field, "invalid"));
    }
    Ok(canonical(values.iter().map(String::as_str)))
}

fn canonical<'a>(values: impl Iterator<Item = &'a str>) -> Vec<String> {
    let given: Vec<&str> = values.collect();
    ALL.iter()
        .filter(|p| given.contains(p))
        .map(|p| (*p).to_owned())
        .collect()
}

/// Rang d'un membre : le sommet, ou un niveau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Top,
    Level(i32),
}

impl Rank {
    /// `actor` agit sur `target` : sommet contre non-sommet, ou niveau strictement supérieur.
    pub fn acts_on(actor: Rank, target: Rank) -> bool {
        match (actor, target) {
            (Rank::Top, Rank::Top) => false,
            (Rank::Top, _) => true,
            (Rank::Level(a), Rank::Level(t)) => a > t,
            (Rank::Level(_), Rank::Top) => false,
        }
    }

    /// `actor` règle un rôle de position `position` : sommet, ou rang du rôle (position + 1,
    /// ADR-0007) strictement inférieur au rang de l'acteur.
    pub fn manages_role(self, position: i32) -> bool {
        match self {
            Rank::Top => true,
            Rank::Level(rank) => position + 1 < rank,
        }
    }

    /// `my_rank` : `null` au sommet.
    pub fn json(self) -> Value {
        match self {
            Rank::Top => Value::Null,
            Rank::Level(n) => json!(n),
        }
    }
}

/// Droits (ordre canonique) et rang d'un membre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effective {
    pub permissions: Vec<String>,
    pub rank: Rank,
}

impl Effective {
    pub fn has(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }
}

/// Droits effectifs des couples (espace, membre) : `spaces` dans `ids`, membre `user` si présent,
/// sinon tous. Une requête.
async fn query(
    conn: &mut PgConnection,
    ids: &[Uuid],
    user: Option<Uuid>,
) -> Result<Vec<(Uuid, Uuid, Effective)>, Problem> {
    let rows = sqlx::query(
        "SELECT m.space_id, m.user_id, \
                COALESCE(sv.owner_id = m.user_id OR g.admin_id = m.user_id, false) AS top, \
                m.permissions AS own, \
                COALESCE(sv.default_permissions, ARRAY[]::text[]) AS defaults, \
                COALESCE(g.add_policy = 'all_members', false) AS all_invite, \
                COALESCE((SELECT array_agg(p) FROM member_roles mr \
                          JOIN roles r ON r.id = mr.role_id AND r.space_id = mr.space_id \
                          CROSS JOIN LATERAL unnest(r.permissions) AS p \
                          WHERE mr.space_id = m.space_id AND mr.user_id = m.user_id), \
                         ARRAY[]::text[]) AS role_permissions, \
                (SELECT max(r.position) FROM member_roles mr JOIN roles r ON r.id = mr.role_id AND r.space_id = mr.space_id \
                 WHERE mr.space_id = m.space_id AND mr.user_id = m.user_id) AS role_rank \
         FROM members m LEFT JOIN servers sv ON sv.space_id = m.space_id \
         LEFT JOIN groups g ON g.space_id = m.space_id \
         WHERE m.space_id = ANY($1) AND ($2::uuid IS NULL OR m.user_id = $2)",
    )
    .bind(ids)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(internal)?;
    Ok(rows
        .iter()
        .map(|r| {
            let own: Vec<String> = r.get("own");
            let (permissions, rank) = if r.get::<bool, _>("top") {
                (ALL.iter().map(|p| (*p).to_owned()).collect(), Rank::Top)
            } else {
                let defaults: Vec<String> = r.get("defaults");
                let from_roles: Vec<String> = r.get("role_permissions");
                let mut all: Vec<&str> = own
                    .iter()
                    .chain(&defaults)
                    .chain(&from_roles)
                    .map(String::as_str)
                    .collect();
                if r.get::<bool, _>("all_invite") {
                    all.push("invite_members");
                }
                let level = match r.get::<Option<i32>, _>("role_rank") {
                    // Rang d'un rôle = position + 1 (ADR-0007) ; les droits en propre seuls restent à 1.
                    Some(position) => position + 1,
                    None if own.is_empty() => 0,
                    None => 1,
                };
                (canonical(all.into_iter()), Rank::Level(level))
            };
            (
                r.get("space_id"),
                r.get("user_id"),
                Effective { permissions, rank },
            )
        })
        .collect())
}

/// Droits de `user` dans chaque espace de `ids` dont il est membre.
pub async fn effective_in(
    conn: &mut PgConnection,
    ids: &[Uuid],
    user: Uuid,
) -> Result<HashMap<Uuid, Effective>, Problem> {
    Ok(query(conn, ids, Some(user))
        .await?
        .into_iter()
        .map(|(space, _, e)| (space, e))
        .collect())
}

/// Droits de `user` dans `space_id` ; non-membre : `404`.
pub async fn effective(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
) -> Result<Effective, Problem> {
    query(conn, &[space_id], Some(user))
        .await?
        .pop()
        .map(|(_, _, e)| e)
        .ok_or_else(not_found)
}

/// Comme `effective`, et `403 permission_denied` sans `permission`.
pub async fn require(
    conn: &mut PgConnection,
    space_id: Uuid,
    user: Uuid,
    permission: &str,
) -> Result<Effective, Problem> {
    let effective = effective(conn, space_id, user).await?;
    if effective.has(permission) {
        Ok(effective)
    } else {
        Err(Problem::new(ProblemCode::PermissionDenied))
    }
}

/// Droits de chaque membre de `space_id`, pour comparer avant et après une écriture.
pub async fn all_members(
    conn: &mut PgConnection,
    space_id: Uuid,
) -> Result<HashMap<Uuid, Effective>, Problem> {
    Ok(query(conn, &[space_id], None)
        .await?
        .into_iter()
        .map(|(_, user, e)| (user, e))
        .collect())
}

/// Membres dont les droits ou le rang diffèrent entre `before` et `after`.
pub fn changed(before: &HashMap<Uuid, Effective>, after: &HashMap<Uuid, Effective>) -> Vec<Uuid> {
    let mut users: Vec<Uuid> = after
        .iter()
        .filter(|(user, e)| before.get(user) != Some(e))
        .map(|(user, _)| *user)
        .collect();
    users.sort();
    users
}
