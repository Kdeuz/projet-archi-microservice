//! Porte de modération (AD-49) : appelée après le commit d'une création ou d'une édition de
//! message de salon, avant toute livraison de ce changement. En E04 elle rend toujours « livrer ».
//! E09 remplace le corps de `gate`.

use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

/// Décision de la porte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Deliver,
}

#[derive(Debug, Default)]
pub struct ModerationGate {
    calls: AtomicU64,
}

impl ModerationGate {
    pub fn new() -> Self {
        Self::default()
    }

    /// Message commité de salon : aucun état changé, aucun délai, aucune requête NATS.
    pub fn gate(&self, _message: &Value) -> Verdict {
        self.calls.fetch_add(1, Ordering::Relaxed);
        Verdict::Deliver
    }

    /// Nombre d'appels depuis le démarrage.
    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::Relaxed)
    }
}
