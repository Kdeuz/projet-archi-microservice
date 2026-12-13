//! Validation de la forme des champs (E01-REQ-07, 08, 44).

use common::{Problem, ProblemCode};

use crate::config::Config;

pub fn username(value: &str, config: &Config) -> Result<(), Problem> {
    let len = value.chars().count();
    let charset_ok = value
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
    if charset_ok && (config.username_min..=config.username_max).contains(&len) {
        Ok(())
    } else {
        Err(Problem::new(ProblemCode::InvalidUsername).with_field_error("username", "invalid"))
    }
}

/// Longueur comptée en valeurs scalaires Unicode (`char`).
pub fn password(value: &str, config: &Config) -> Result<(), Problem> {
    let len = value.chars().count();
    if (config.password_min..=config.password_max).contains(&len) {
        Ok(())
    } else {
        Err(Problem::new(ProblemCode::InvalidPassword).with_field_error("password", "invalid"))
    }
}

/// Forme minimale d'une adresse : `local@domaine.tld`, sans espace, 254 caractères au plus.
pub fn email(value: &str) -> Result<(), Problem> {
    let ok = value.len() <= 254
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
        && value.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        });
    if ok {
        Ok(())
    } else {
        Err(Problem::new(ProblemCode::ValidationFailed).with_field_error("email", "invalid"))
    }
}
