//! Mentions d'un message (AD-72) : lecture des jetons hors du code, puis rétention des cibles
//! permises, à l'envoi et à l'édition. Une cible non retenue reste du texte, sans erreur.

use std::collections::HashSet;

use common::{Problem, ProblemCode};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    conversations::{Access, Scope, internal, not_found, reads_channel_sql},
    permissions,
};

/// Jetons lus dans le contenu, doublons ôtés, dans l'ordre de première apparition.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    pub users: Vec<Uuid>,
    pub roles: Vec<Uuid>,
    pub everyone: bool,
}

impl Tokens {
    pub fn is_empty(&self) -> bool {
        self.users.is_empty() && self.roles.is_empty() && !self.everyone
    }
}

/// Cibles retenues, telles qu'elles se stockent et se rendent.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Mentions {
    pub user_ids: Vec<Uuid>,
    pub role_ids: Vec<Uuid>,
    pub everyone: bool,
}

fn push_unique(list: &mut Vec<Uuid>, id: Uuid) {
    if !list.contains(&id) {
        list.push(id);
    }
}

/// UUID `<@…>` ou `<@&…>` commençant à `rest` (après `<@`), et longueur lue.
fn token(rest: &str) -> Option<(bool, Uuid, usize)> {
    let (role, body) = match rest.strip_prefix('&') {
        Some(b) => (true, b),
        None => (false, rest),
    };
    let end = body.find('>')?;
    let raw = &body[..end];
    // Forme canonique à tirets seule : 36 octets ASCII.
    if raw.len() != 36 {
        return None;
    }
    let id = Uuid::parse_str(raw).ok()?;
    Some((role, id, usize::from(role) + end + 1))
}

/// Un passage sur `content`. Une suite de n accents graves ouvre un code fermé par la prochaine
/// suite de même longueur ; sans fermeture, la suite reste du texte.
pub fn parse(content: &str) -> Tokens {
    let mut out = Tokens::default();
    let bytes = content.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'`' => {
                let start = i;
                while i < bytes.len() && bytes[i] == b'`' {
                    i += 1;
                }
                let n = i - start;
                // Cherche la prochaine suite de même longueur exactement.
                let mut j = i;
                let mut close = None;
                while j < bytes.len() {
                    if bytes[j] == b'`' {
                        let s = j;
                        while j < bytes.len() && bytes[j] == b'`' {
                            j += 1;
                        }
                        if j - s == n {
                            close = Some(j);
                            break;
                        }
                    } else {
                        j += 1;
                    }
                }
                if let Some(end) = close {
                    i = end;
                }
            }
            b'<' if content[i..].starts_with("<@") => {
                if let Some((role, id, len)) = token(&content[i + 2..]) {
                    if role {
                        push_unique(&mut out.roles, id);
                    } else {
                        push_unique(&mut out.users, id);
                    }
                    i += 2 + len;
                } else {
                    i += 1;
                }
            }
            b'@' if content[i..].starts_with("@everyone")
                && !content[i + 9..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_') =>
            {
                out.everyone = true;
                i += "@everyone".len();
            }
            _ => i += 1,
        }
    }
    out
}

fn too_many() -> Problem {
    Problem::new(ProblemCode::ValidationFailed).with_field_error("content", "invalid")
}

/// Retient les cibles permises : au plus trois requêtes, aucune sans jeton (AD-78).
pub async fn retain(
    tx: &mut PgConnection,
    access: &Access,
    tokens: &Tokens,
    max: usize,
) -> Result<Mentions, Problem> {
    let mut out = Mentions::default();
    if tokens.is_empty() {
        return Ok(out);
    }
    // Utilisateurs.
    if !tokens.users.is_empty() {
        match access.scope {
            Scope::Dm { other } => {
                out.user_ids = tokens
                    .users
                    .iter()
                    .copied()
                    .filter(|u| *u == access.me || Some(*u) == other)
                    .collect();
            }
            Scope::Group { space_id } => {
                let found: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT m.user_id FROM members m WHERE m.space_id = $1 AND m.user_id = ANY($2)",
                )
                .bind(space_id)
                .bind(&tokens.users)
                .fetch_all(&mut *tx)
                .await
                .map_err(internal)?;
                out.user_ids = ordered(&tokens.users, found);
            }
            Scope::Channel { space_id } => {
                let channel_id = access.channel_id.ok_or_else(not_found)?;
                let found: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                    "SELECT m.user_id FROM members m \
                     JOIN channels ch ON ch.conversation_id = $3 \
                     WHERE m.space_id = $1 AND m.user_id = ANY($2) AND {}",
                    reads_channel_sql("ch", "m.user_id")
                )))
                .bind(space_id)
                .bind(&tokens.users)
                .bind(channel_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(internal)?;
                out.user_ids = ordered(&tokens.users, found);
            }
        }
    }
    // Rôles et @everyone : jamais en MP ; sinon le droit `mention_everyone`, relu ici (INV-1).
    if (!tokens.roles.is_empty() || tokens.everyone)
        && let Some(space_id) = access.space_id()
        && permissions::effective(tx, space_id, access.me)
            .await?
            .has("mention_everyone")
    {
        out.everyone = tokens.everyone;
        if matches!(access.scope, Scope::Channel { .. }) && !tokens.roles.is_empty() {
            let found: Vec<Uuid> =
                sqlx::query_scalar("SELECT id FROM roles WHERE space_id = $1 AND id = ANY($2)")
                    .bind(space_id)
                    .bind(&tokens.roles)
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(internal)?;
            out.role_ids = ordered(&tokens.roles, found);
        }
    }
    if out.user_ids.len() + out.role_ids.len() > max {
        return Err(too_many());
    }
    Ok(out)
}

/// `wanted` filtré sur `found`, dans l'ordre des jetons.
fn ordered(wanted: &[Uuid], found: Vec<Uuid>) -> Vec<Uuid> {
    let found: HashSet<Uuid> = found.into_iter().collect();
    wanted
        .iter()
        .copied()
        .filter(|u| found.contains(u))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "018f0000-0000-7000-8000-000000000001";
    const B: &str = "018f0000-0000-7000-8000-000000000002";

    fn id(s: &str) -> Uuid {
        s.parse().unwrap()
    }

    #[test]
    fn reads_users_roles_and_everyone_in_order_without_duplicates() {
        let t = parse(&format!(
            "hi <@{B}> <@{A}> <@{B}> <@&{A}> @everyone @everyone"
        ));
        assert_eq!(t.users, vec![id(B), id(A)]);
        assert_eq!(t.roles, vec![id(A)]);
        assert!(t.everyone);
    }

    #[test]
    fn everyone_needs_a_word_boundary() {
        assert!(parse("@everyonex @everyone2 @everyone_ops").is_empty());
        assert!(parse("@everyone, ok").everyone);
        assert!(parse("fin @everyone").everyone);
    }

    #[test]
    fn plain_text_has_no_token() {
        assert!(parse("bonjour @tous <@> <@nope> <@&> everyone").is_empty());
        assert!(parse(&format!("<@{A}")).is_empty());
        assert!(parse(&format!("<@{}>", A.replace('-', ""))).is_empty());
    }

    #[test]
    fn code_spans_and_blocks_hide_tokens() {
        assert!(parse(&format!("`<@{A}>` ``@everyone``")).is_empty());
        assert!(parse(&format!("```\n<@{A}> @everyone\n```")).is_empty());
        let t = parse(&format!("`<@{A}>` <@{B}>"));
        assert_eq!(t.users, vec![id(B)]);
        // Une suite plus courte ne ferme pas une plus longue.
        assert!(parse(&format!("``a ` <@{A}> ``")).is_empty());
    }

    #[test]
    fn an_unclosed_run_stays_text() {
        let t = parse(&format!("`<@{A}> @everyone"));
        assert_eq!(t.users, vec![id(A)]);
        assert!(t.everyone);
        let t = parse(&format!("```<@{A}>``"));
        assert_eq!(t.users, vec![id(A)]);
    }

    #[test]
    fn multibyte_text_is_safe() {
        let t = parse(&format!("héllo 👍 <@{A}> é@everyone"));
        assert_eq!(t.users, vec![id(A)]);
        assert!(t.everyone);
    }
}
