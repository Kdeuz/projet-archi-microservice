---
id: 6
type: story
title: "Backend : journal d'audit lisible, compte supprimé et export"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-68, E05-REQ-69, E05-REQ-70, E05-REQ-71, E05-REQ-72]
okrs: []
invariants: [INV-1, INV-2, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/tickets/story-backend-compte-supprime-et-export-dans-les-serveurs.md, docs/adr/ADR-0005-consommateur-sans-perte.md]
after: [5]
refined: true
hitl: false
risk: medium
---

# Backend : journal d'audit lisible, compte supprimé et export

## Description

Un détenteur du droit de lire le journal le parcourt page par page, avec les pseudos courants et sans texte de message. Un compte supprimé perd rôles, droits, bannissements et signalements, et reste anonyme comme décideur d'alerte. Un export contient ses rôles, son échéance de muet et ses signalements. Aucune migration.

## Requirements

Route et types : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`http.core` `GET /spaces/{id}/audit-log`, `types.audit_entry`, `audit_details`, `limits.audit_log_page`, `export_parts`). Lecture et suppression : [arch-epic, Component and state flows](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#component-and-state-flows), AD-64 ; consommateur `identity.user.deleted` de E02 (AD-34) et E03 (AD-39).

Lecture du journal

- **E05-REQ-69 — Lire le journal :** QUAND un détenteur de `view_audit_log` appelle `GET /spaces/{id}/audit-log`, `core` doit rendre les lignes de l'espace, de la plus récente à la plus ancienne, et répondre `200`.
- **Pages :** QUAND la requête porte `before` et `limit`, `core` doit rendre au plus `limit` lignes antérieures à `before`, 50 par défaut et 100 au plus.
- **Limite hors borne :** SI `limit` vaut moins de 1 ou plus de 100, ALORS `core` doit répondre `422 validation_failed`.
- **Pseudos courants :** QUAND `core` rend une ligne, `core` doit joindre le pseudo de l'acteur et de la cible lu dans `profile_copies`, `null` pour un pseudonyme.
- **E05-REQ-70 — Lecture refusée :** SI un membre sans `view_audit_log` appelle la route, ALORS `core` doit répondre `403 permission_denied`.
- **Espace d'autrui (INV-2) :** SI un non-membre appelle la route, ALORS `core` doit répondre `404 not_found`.
- **E05-REQ-68 — Journal sobre :** QUAND `core` rend une ligne, `details` ne doit porter aucun texte de message, aucun nom et aucun identifiant d'utilisateur.

Compte supprimé

- **E05-REQ-71 — Compte supprimé :** QUAND `core` traite `identity.user.deleted`, `core` doit effacer les lignes `bans` et `alert_reports` du compte, dans l'ordre des verrous de E03.
- **Décideur anonyme :** QUAND `core` traite `identity.user.deleted`, `core` doit mettre `decided_by` à `null` sur chaque alerte décidée par le compte.
- **Rôles du compte :** QUAND `core` retire le compte de ses espaces, `core` doit effacer ses rôles et droits en propre par la cascade de `members`.
- **Journal pseudonymisé (INV-8) :** QUAND `core` traite `identity.user.deleted`, `core` doit garder les lignes de E05 du compte sous pseudonyme par le chemin de E03 (AD-42), sans code nouveau.
- **Rejeu :** QUAND `core` reçoit de nouveau le même `identity.user.deleted`, `core` doit n'écrire rien de plus (ADR-0005).

Export

- **E05-REQ-72 — Export :** QUAND `core` produit la part `core.memberships` d'un export, `core` doit y joindre, par espace, les noms de ses rôles et `muted_until`.
- **Signalements exportés :** QUAND `core` produit un export, `core` doit ajouter la part `core.reports` avec, par signalement, l'identifiant du message, la conversation, la date et le statut de l'alerte.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-2` (lecture réservée), `INV-8` (journal en ajout seul, pseudonymisé) ; AD-34, AD-42, AD-64 ; ADR-0005.
- Must not change: déclencheur d'ajout seul de `audit_log` ; succession du propriétaire et de l'admin à la suppression d'un compte (E03, E04) ; parts d'export existantes.
- Hors story : lecture des lignes de E09 (`message.masked`, `alert.opened`), qui suivent la même route sans changement.

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-69 | B, avec `view_audit_log`, lit `limit=2`, puis `before` | deux lignes récentes, puis les deux suivantes | `cargo test -p core` |
| Limite hors borne | `limit=101` | `422 validation_failed` | `cargo test -p core` |
| E05-REQ-70 | C, sans le droit | `403 permission_denied` | `cargo test -p core` |
| INV-2 | non-membre | `404 not_found` | `cargo test -p core` |
| E05-REQ-68 | chaque action de E05 au journal | `details` sans texte, nom ni identifiant d'utilisateur | `cargo test -p core` |
| Pseudos courants | C change de pseudo | la lecture rend le nouveau pseudo | `cargo test -p core` |
| E05-REQ-71 | B, banni d'un serveur, reporter et décideur, supprime son compte | `decided_by` `null` ; aucune ligne `bans` ni `alert_reports` de B ; aucun identifiant de B dans `audit_log` | `cargo test -p core` |
| Rejeu | même événement deux fois | aucune écriture de plus | `cargo test -p core` |
| E05-REQ-72 | export de C, muet avec un rôle, qui a signalé | `core.memberships` avec noms de rôles et `muted_until` ; `core.reports` sans texte de message | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` : B, avec `view_audit_log`, lit le journal par pages ; C, sans le droit, reçoit `403` ; B, qui a décidé une alerte, supprime son compte et `decided_by` passe à `null`, sans identifiant de B dans `audit_log`, `bans` ni `alert_reports` ; un export de C contient les noms de rôles, `muted_until` et `core.reports`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-64), section Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-39, AD-42)
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-34)
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md
