//! Registre de présence en mémoire et état effectif (AD-26). Aucune E/S : les effets partent par
//! des canaux, l'horloge est un paramètre.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Online,
    Away,
    Dnd,
    Offline,
}

/// Ce que le registre demande à une connexion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outbound {
    /// Trame texte JSON.
    Frame(String),
    /// Fermeture avec ce code.
    Close(u16),
}

/// État vu par les autres, à publier sur `gateway.presence.changed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub user_id: Uuid,
    pub status: Status,
}

struct Conn {
    sid: Uuid,
    ready: bool,
    revoked: bool,
    tx: UnboundedSender<Outbound>,
}

struct UserEntry {
    chosen: Option<Status>,
    conns: HashMap<Uuid, Conn>,
    last_activity: Instant,
    last_self: Option<(Status, Status)>,
    /// Dernier état publié ; `None` tant que rien n'est publié.
    published: Option<Status>,
}

pub struct Registry {
    idle_after: Duration,
    changes: UnboundedSender<Change>,
    users: Mutex<HashMap<Uuid, UserEntry>>,
}

fn self_frame(chosen: Status, effective: Status) -> Outbound {
    Outbound::Frame(
        json!({ "type": "presence.self", "data": { "chosen": chosen, "effective": effective } })
            .to_string(),
    )
}

impl UserEntry {
    /// Recalcule l'état effectif ; envoie `presence.self` si `(chosen, effective)` a changé et
    /// publie si l'état vu par les autres a changé. Retourne `true` si `presence.self` est parti.
    /// Sans état choisi connu : rien.
    fn recompute(
        &mut self,
        user_id: Uuid,
        idle_after: Duration,
        changes: &UnboundedSender<Change>,
        now: Instant,
    ) -> bool {
        let Some(chosen) = self.chosen else {
            return false;
        };
        let has_ready = self.conns.values().any(|c| c.ready);
        let effective = if !has_ready {
            Status::Offline
        } else if chosen == Status::Online && now.duration_since(self.last_activity) >= idle_after {
            Status::Away
        } else {
            chosen
        };
        let mut sent = false;
        if self.last_self != Some((chosen, effective)) {
            self.last_self = Some((chosen, effective));
            let frame = self_frame(chosen, effective);
            for conn in self.conns.values().filter(|c| c.ready) {
                let _ = conn.tx.send(frame.clone());
            }
            sent = true;
        }
        // Rien publié et aucune connexion prête : rien à publier ni à retirer.
        let publish = match self.published {
            None => has_ready,
            Some(p) => p != effective,
        };
        if publish {
            self.published = Some(effective);
            let _ = changes.send(Change {
                user_id,
                status: effective,
            });
        }
        sent
    }
}

impl Registry {
    pub fn new(idle_after: Duration, changes: UnboundedSender<Change>) -> Self {
        Self {
            idle_after,
            changes,
            users: Mutex::new(HashMap::new()),
        }
    }

    /// Connexion acceptée, pas encore vérifiée : connue des révocations, absente de la présence.
    pub fn register_pending(
        &self,
        user_id: Uuid,
        conn_id: Uuid,
        sid: Uuid,
        tx: UnboundedSender<Outbound>,
        now: Instant,
    ) {
        let mut users = self.users.lock().unwrap();
        let entry = users.entry(user_id).or_insert_with(|| UserEntry {
            chosen: None,
            conns: HashMap::new(),
            last_activity: now,
            last_self: None,
            published: None,
        });
        entry.conns.insert(
            conn_id,
            Conn {
                sid,
                ready: false,
                revoked: false,
                tx,
            },
        );
    }

    /// Vérification réussie : la connexion devient prête et reçoit `presence.self`. `chosen` vient
    /// de la réponse de `identity`. Retourne `false`, sans rien faire, si la connexion est
    /// révoquée ou absente : l'appelant ferme en `4003`.
    pub fn mark_ready(&self, user_id: Uuid, conn_id: Uuid, chosen: Status, now: Instant) -> bool {
        let mut users = self.users.lock().unwrap();
        let Some(entry) = users.get_mut(&user_id) else {
            return false;
        };
        if entry.conns.get(&conn_id).is_none_or(|c| c.revoked) {
            return false;
        }
        if !entry.conns.values().any(|c| c.ready) {
            entry.last_activity = now;
        }
        entry.chosen = Some(chosen);
        if let Some(conn) = entry.conns.get_mut(&conn_id) {
            conn.ready = true;
        }
        let broadcast = entry.recompute(user_id, self.idle_after, &self.changes, now);
        if !broadcast && let (Some(c), Some(conn)) = (entry.chosen, entry.conns.get(&conn_id)) {
            let effective = entry.last_self.map_or(c, |(_, e)| e);
            let _ = conn.tx.send(self_frame(c, effective));
        }
        true
    }

    /// `identity.presence.chosen` : sans entrée pour cet utilisateur, rien.
    pub fn set_chosen(&self, user_id: Uuid, status: Status, now: Instant) {
        let mut users = self.users.lock().unwrap();
        if let Some(entry) = users.get_mut(&user_id) {
            entry.chosen = Some(status);
            entry.recompute(user_id, self.idle_after, &self.changes, now);
        }
    }

    /// Trame `activity` d'une connexion prête.
    pub fn activity(&self, user_id: Uuid, conn_id: Uuid, now: Instant) {
        let mut users = self.users.lock().unwrap();
        if let Some(entry) = users.get_mut(&user_id)
            && entry.conns.get(&conn_id).is_some_and(|c| c.ready)
        {
            entry.last_activity = now;
            entry.recompute(user_id, self.idle_after, &self.changes, now);
        }
    }

    /// Connexion fermée ; la dernière retire l'entrée après avoir publié `offline` si besoin.
    pub fn close(&self, user_id: Uuid, conn_id: Uuid, now: Instant) {
        let mut users = self.users.lock().unwrap();
        let Some(entry) = users.get_mut(&user_id) else {
            return;
        };
        entry.conns.remove(&conn_id);
        entry.recompute(user_id, self.idle_after, &self.changes, now);
        if entry.conns.is_empty() {
            users.remove(&user_id);
        }
    }

    /// `identity.session.revoked` : ferme en `4003` chaque connexion, prête ou en attente, dont le
    /// `sid` figure dans la liste.
    pub fn revoke(&self, session_ids: &[Uuid]) {
        let mut users = self.users.lock().unwrap();
        for conn in users.values_mut().flat_map(|e| e.conns.values_mut()) {
            if session_ids.contains(&conn.sid) {
                conn.revoked = true;
                let _ = conn.tx.send(Outbound::Close(4003));
            }
        }
    }

    /// `identity.user.deleted` : ferme en `4003` chaque connexion du compte, prête ou en attente.
    /// `close` retire l'entrée à la dernière connexion fermée.
    pub fn revoke_user(&self, user_id: Uuid) {
        let mut users = self.users.lock().unwrap();
        if let Some(entry) = users.get_mut(&user_id) {
            for conn in entry.conns.values_mut() {
                conn.revoked = true;
                let _ = conn.tx.send(Outbound::Close(4003));
            }
        }
    }

    /// Balayage d'inactivité.
    pub fn sweep(&self, now: Instant) {
        let mut users = self.users.lock().unwrap();
        for (user_id, entry) in users.iter_mut() {
            entry.recompute(*user_id, self.idle_after, &self.changes, now);
        }
    }

    pub fn user_count(&self) -> usize {
        self.users.lock().unwrap().len()
    }

    /// Connexions WebSocket ouvertes, en attente et prêtes.
    pub fn connection_count(&self) -> usize {
        self.users
            .lock()
            .unwrap()
            .values()
            .map(|e| e.conns.len())
            .sum()
    }

    /// `delivery.<user_id>` : envoie la trame à chaque connexion prête et non révoquée du compte.
    pub fn deliver(&self, user_id: Uuid, frame: &str) {
        let users = self.users.lock().unwrap();
        if let Some(entry) = users.get(&user_id) {
            for conn in entry.conns.values().filter(|c| c.ready && !c.revoked) {
                let _ = conn.tx.send(Outbound::Frame(frame.to_owned()));
            }
        }
    }

    /// État vu par les autres : le dernier état publié, `offline` sans entrée ni publication.
    pub fn statuses(&self, ids: &[Uuid]) -> Vec<(Uuid, Status)> {
        let users = self.users.lock().unwrap();
        ids.iter()
            .map(|id| {
                let status = users
                    .get(id)
                    .and_then(|e| e.published)
                    .unwrap_or(Status::Offline);
                (*id, status)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

    use super::*;

    const IDLE: Duration = Duration::from_secs(300);

    struct Fixture {
        reg: Registry,
        changes: UnboundedReceiver<Change>,
        t0: Instant,
        user: Uuid,
    }

    struct Client {
        id: Uuid,
        rx: UnboundedReceiver<Outbound>,
    }

    impl Fixture {
        fn new() -> Self {
            let (tx, changes) = unbounded_channel();
            Self {
                reg: Registry::new(IDLE, tx),
                changes,
                t0: Instant::now(),
                user: Uuid::now_v7(),
            }
        }

        fn connect(&self, chosen: Status) -> Client {
            let (tx, rx) = unbounded_channel();
            let id = Uuid::now_v7();
            self.reg
                .register_pending(self.user, id, Uuid::now_v7(), tx, self.t0);
            self.reg.mark_ready(self.user, id, chosen, self.t0);
            Client { id, rx }
        }

        fn published(&mut self) -> Vec<Status> {
            let mut out = vec![];
            while let Ok(c) = self.changes.try_recv() {
                assert_eq!(c.user_id, self.user);
                out.push(c.status);
            }
            out
        }
    }

    impl Client {
        fn frames(&mut self) -> Vec<String> {
            let mut out = vec![];
            while let Ok(o) = self.rx.try_recv() {
                if let Outbound::Frame(f) = o {
                    out.push(f);
                }
            }
            out
        }
    }

    fn selfs(chosen: &str, effective: &str) -> String {
        json!({ "type": "presence.self", "data": { "chosen": chosen, "effective": effective } })
            .to_string()
    }

    #[test]
    fn opening_sends_self_and_publishes_online() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Online);
        assert_eq!(c.frames(), vec![selfs("online", "online")]);
        assert_eq!(f.published(), vec![Status::Online]);
    }

    #[test]
    fn idle_for_300_seconds_turns_away_then_activity_restores() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Online);
        f.published();
        c.frames();
        f.reg.sweep(f.t0 + IDLE - Duration::from_secs(1));
        assert!(f.published().is_empty());
        f.reg.sweep(f.t0 + IDLE);
        assert_eq!(c.frames(), vec![selfs("online", "away")]);
        assert_eq!(f.published(), vec![Status::Away]);
        f.reg
            .activity(f.user, c.id, f.t0 + IDLE + Duration::from_secs(5));
        assert_eq!(c.frames(), vec![selfs("online", "online")]);
        assert_eq!(f.published(), vec![Status::Online]);
    }

    #[test]
    fn activity_that_changes_nothing_publishes_and_sends_nothing() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Online);
        f.published();
        c.frames();
        f.reg.activity(f.user, c.id, f.t0 + Duration::from_secs(10));
        f.reg.activity(f.user, c.id, f.t0 + Duration::from_secs(70));
        assert!(f.published().is_empty());
        assert!(c.frames().is_empty());
    }

    #[test]
    fn chosen_offline_is_published_offline_and_other_states_never_idle() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Online);
        f.published();
        c.frames();
        f.reg.set_chosen(f.user, Status::Offline, f.t0);
        assert_eq!(c.frames(), vec![selfs("offline", "offline")]);
        assert_eq!(f.published(), vec![Status::Offline]);
        f.reg.set_chosen(f.user, Status::Dnd, f.t0);
        f.reg.sweep(f.t0 + IDLE * 2);
        assert_eq!(c.frames(), vec![selfs("dnd", "dnd")]);
        assert_eq!(f.published(), vec![Status::Dnd]);
    }

    #[test]
    fn chosen_away_is_away_even_with_activity() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Away);
        assert_eq!(c.frames(), vec![selfs("away", "away")]);
        f.reg.activity(f.user, c.id, f.t0);
        assert_eq!(f.published(), vec![Status::Away]);
    }

    #[test]
    fn last_connection_closing_publishes_offline_once() {
        let mut f = Fixture::new();
        let a = f.connect(Status::Online);
        let mut b = f.connect(Status::Online);
        assert_eq!(f.published(), vec![Status::Online]);
        b.frames();
        f.reg.close(f.user, a.id, f.t0);
        assert!(f.published().is_empty());
        assert!(b.frames().is_empty());
        f.reg.close(f.user, b.id, f.t0);
        assert_eq!(f.published(), vec![Status::Offline]);
        assert_eq!(f.reg.user_count(), 0);
    }

    #[test]
    fn unknown_chosen_state_publishes_nothing_and_events_without_entry_are_dropped() {
        let mut f = Fixture::new();
        f.reg.set_chosen(f.user, Status::Dnd, f.t0);
        assert_eq!(f.reg.user_count(), 0);
        let (tx, mut rx) = unbounded_channel();
        let id = Uuid::now_v7();
        f.reg.register_pending(f.user, id, Uuid::now_v7(), tx, f.t0);
        f.reg.sweep(f.t0 + IDLE * 2);
        f.reg.activity(f.user, id, f.t0);
        f.reg.close(f.user, id, f.t0);
        assert!(f.published().is_empty());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn pending_connection_publishes_nothing_even_with_a_chosen_event() {
        let mut f = Fixture::new();
        let (tx, _rx) = unbounded_channel();
        f.reg
            .register_pending(f.user, Uuid::now_v7(), Uuid::now_v7(), tx, f.t0);
        f.reg.set_chosen(f.user, Status::Dnd, f.t0);
        assert!(f.published().is_empty());
    }

    #[test]
    fn revoked_connection_is_never_made_ready() {
        let mut f = Fixture::new();
        let (tx, mut rx) = unbounded_channel();
        let (id, sid) = (Uuid::now_v7(), Uuid::now_v7());
        f.reg.register_pending(f.user, id, sid, tx, f.t0);
        f.reg.revoke(&[sid]);
        assert!(!f.reg.mark_ready(f.user, id, Status::Online, f.t0));
        assert_eq!(rx.try_recv().unwrap(), Outbound::Close(4003));
        assert!(rx.try_recv().is_err());
        assert!(f.published().is_empty());
    }

    #[test]
    fn revoke_user_closes_every_connection_and_close_forgets_the_user() {
        let f = Fixture::new();
        let other = Uuid::now_v7();
        let (tx1, mut rx1) = unbounded_channel();
        let (tx2, mut rx2) = unbounded_channel();
        let (tx3, mut rx3) = unbounded_channel();
        let (a, b, c) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        f.reg.register_pending(f.user, a, Uuid::now_v7(), tx1, f.t0);
        f.reg.register_pending(f.user, b, Uuid::now_v7(), tx2, f.t0);
        f.reg.register_pending(other, c, Uuid::now_v7(), tx3, f.t0);
        assert!(f.reg.mark_ready(f.user, a, Status::Online, f.t0));
        f.reg.revoke_user(f.user);
        assert_eq!(
            rx1.try_recv().unwrap(),
            Outbound::Frame(selfs("online", "online"))
        );
        assert_eq!(rx1.try_recv().unwrap(), Outbound::Close(4003));
        assert_eq!(rx2.try_recv().unwrap(), Outbound::Close(4003));
        assert!(rx3.try_recv().is_err());
        assert!(!f.reg.mark_ready(f.user, b, Status::Online, f.t0));
        f.reg.close(f.user, a, f.t0);
        f.reg.close(f.user, b, f.t0);
        assert_eq!(f.reg.user_count(), 1);
    }

    #[test]
    fn connection_count_sums_connections_of_all_users() {
        let f = Fixture::new();
        let a = f.connect(Status::Online);
        let _b = f.connect(Status::Online);
        let (tx, _rx) = unbounded_channel();
        let (other, other_conn) = (Uuid::now_v7(), Uuid::now_v7());
        f.reg
            .register_pending(other, other_conn, Uuid::now_v7(), tx, f.t0);
        assert_eq!(f.reg.connection_count(), 3);
        f.reg.close(f.user, a.id, f.t0);
        assert_eq!(f.reg.connection_count(), 2);
    }

    #[test]
    fn chosen_offline_at_open_is_published_offline_once() {
        let mut f = Fixture::new();
        let mut c = f.connect(Status::Offline);
        assert_eq!(c.frames(), vec![selfs("offline", "offline")]);
        assert_eq!(f.published(), vec![Status::Offline]);
        f.reg.activity(f.user, c.id, f.t0);
        assert!(f.published().is_empty());
    }

    #[test]
    fn revoke_closes_only_matching_sessions_pending_or_ready() {
        let f = Fixture::new();
        let (tx1, mut rx1) = unbounded_channel();
        let (tx2, mut rx2) = unbounded_channel();
        let (c1, c2, s1, s2) = (
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
            Uuid::now_v7(),
        );
        f.reg.register_pending(f.user, c1, s1, tx1, f.t0);
        f.reg.register_pending(f.user, c2, s2, tx2, f.t0);
        f.reg.revoke(&[s1]);
        assert_eq!(rx1.try_recv().unwrap(), Outbound::Close(4003));
        assert!(rx2.try_recv().is_err());
    }

    #[test]
    fn deliver_reaches_ready_connections_only() {
        let f = Fixture::new();
        let mut a = f.connect(Status::Online);
        let mut b = f.connect(Status::Online);
        let (tx, mut pending_rx) = unbounded_channel();
        f.reg
            .register_pending(f.user, Uuid::now_v7(), Uuid::now_v7(), tx, f.t0);
        a.frames();
        b.frames();
        f.reg.deliver(f.user, "x");
        f.reg.deliver(Uuid::now_v7(), "y");
        assert_eq!(a.frames(), vec!["x".to_owned()]);
        assert_eq!(b.frames(), vec!["x".to_owned()]);
        assert!(pending_rx.try_recv().is_err());
    }

    #[test]
    fn deliver_skips_revoked_connections() {
        let f = Fixture::new();
        let sid = Uuid::now_v7();
        let (tx, mut rx) = unbounded_channel();
        let id = Uuid::now_v7();
        f.reg.register_pending(f.user, id, sid, tx, f.t0);
        f.reg.mark_ready(f.user, id, Status::Online, f.t0);
        f.reg.revoke(&[sid]);
        while rx.try_recv().is_ok() {}
        f.reg.deliver(f.user, "x");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn statuses_are_published_state_else_offline() {
        let f = Fixture::new();
        let other = Uuid::now_v7();
        assert_eq!(f.reg.statuses(&[f.user]), vec![(f.user, Status::Offline)]);
        let _c = f.connect(Status::Dnd);
        assert_eq!(
            f.reg.statuses(&[f.user, other]),
            vec![(f.user, Status::Dnd), (other, Status::Offline)]
        );
    }
}
