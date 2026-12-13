//! Limites de débit en mémoire avec `governor` (AD-25). Une seule instance de `identity`.

use std::{num::NonZeroU32, time::Duration};

use common::{Problem, ProblemCode};
use governor::{
    Quota, RateLimiter,
    clock::{Clock, DefaultClock},
    state::keyed::DefaultKeyedStateStore,
};

use crate::config::Config;

type Keyed = RateLimiter<String, DefaultKeyedStateStore<String>, DefaultClock>;

pub struct Limiters {
    login_identifier: Keyed,
    login_ip: Keyed,
    email_address: Keyed,
}

fn keyed((count, window): (u32, Duration)) -> Keyed {
    RateLimiter::keyed(quota(count, window))
}

/// `count` demandes par fenêtre au plus : la rafale vaut `count` et la fenêtre entière
/// rend un seul jeton, pour ne jamais dépasser `count` sur une fenêtre glissante.
fn quota(count: u32, window: Duration) -> Quota {
    let burst = NonZeroU32::new(count.max(1)).expect("au moins 1");
    Quota::with_period(window)
        .expect("période non nulle")
        .allow_burst(burst)
}

fn check(limiter: &Keyed, key: &str) -> Result<(), Problem> {
    limiter.check_key(&key.to_owned()).map_err(|not_until| {
        let wait = not_until.wait_time_from(DefaultClock::default().now());
        Problem::new(ProblemCode::RateLimited).retry_after(wait.as_secs() + 1)
    })
}

impl Limiters {
    pub fn new(config: &Config) -> Self {
        Self {
            login_identifier: keyed(config.login_per_identifier),
            login_ip: keyed(config.login_per_ip),
            email_address: keyed(config.email_per_address),
        }
    }

    /// Une tentative de connexion : l'IP d'abord, puis l'identifiant (en minuscules).
    pub fn check_login(&self, ip: &str, identifier: &str) -> Result<(), Problem> {
        check(&self.login_ip, ip)?;
        check(&self.login_identifier, &identifier.to_lowercase())
    }

    /// Une demande d'e-mail pour l'adresse soumise, qu'un compte existe ou non.
    pub fn check_email(&self, address: &str) -> Result<(), Problem> {
        check(&self.email_address, &address.trim().to_lowercase())
    }

    /// Libère les clés dont le compteur est revenu au repos.
    pub fn sweep(&self) {
        for l in [&self.login_identifier, &self.login_ip, &self.email_address] {
            l.retain_recent();
            l.shrink_to_fit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use governor::clock::FakeRelativeClock;

    #[test]
    fn never_allows_more_than_count_per_window() {
        let window = Duration::from_secs(900);
        let clock = FakeRelativeClock::default();
        let limiter = RateLimiter::dashmap_with_clock(quota(5, window), clock.clone());
        for _ in 0..5 {
            assert!(limiter.check_key(&"k".to_owned()).is_ok());
        }
        assert!(limiter.check_key(&"k".to_owned()).is_err());
        // Un cinquième de fenêtre plus tard : toujours refusé.
        clock.advance(window / 5);
        assert!(limiter.check_key(&"k".to_owned()).is_err());
        clock.advance(window);
        assert!(limiter.check_key(&"k".to_owned()).is_ok());
    }
}
