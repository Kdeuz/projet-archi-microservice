---
id: 2
type: story
title: "Backend : droits en propre dans un groupe privé"
parent: epic-droits-et-moderation-manuelle
covers: [E05-REQ-64, E05-REQ-03, E05-REQ-04, E05-REQ-05, E05-REQ-09, E05-REQ-18, E05-REQ-19, E05-REQ-20, E05-REQ-21, E05-REQ-22, E05-REQ-24, E05-REQ-25, E05-REQ-66]
okrs: []
invariants: [INV-1, INV-8]
context: [docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml, docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/contract.yaml]
after: [1]
refined: true
hitl: false
risk: medium
---

# Backend : droits en propre dans un groupe privé

## Description

L'admin d'un groupe accorde des droits en propre à un membre, qui agit ensuite par ce droit. Les contrôles d'admin de E03 (exclusion, retrait, ajout) passent par le calcul des droits de la story 1 ; la règle d'ajout `add_policy` devient le droit d'inviter. Aucune migration : `members.permissions` existe depuis `0020_roles`.

## Requirements

Routes et codes : [contract.yaml](../arch-epic-droits-et-moderation-manuelle/contract.yaml) (`permissions.effective`, `http.core` `PUT /spaces/{id}/members/{user_id}/permissions`, `changed_by_e05`). Règles : AD-58 et AD-59 de l'[arch-epic](../arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#invariants-and-decisions).

- **E05-REQ-03 — Droits en groupe :** QUAND `core` calcule les droits d'un membre de groupe, `core` doit rendre ses droits en propre, plus `invite_members` si `add_policy = all_members`.
- **Rang en groupe :** QUAND `core` calcule le rang d'un membre de groupe, `core` doit rendre 1 s'il a un droit en propre, 0 sinon.
- **E05-REQ-04 — Sommet :** QUAND `core` calcule les droits de l'admin d'un groupe, `core` doit rendre les huit droits et un rang sommet.
- **E05-REQ-18 — En propre, groupe :** QUAND l'admin soumet `PUT /spaces/{id}/members/{user_id}/permissions` dans un groupe, `core` doit remplacer les droits en propre du membre et répondre `200`.
- **E05-REQ-19 — Groupe, admin seul :** SI un membre autre que l'admin soumet cette route dans un groupe, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-20 — Groupe sans rôles :** SI les droits soumis dans un groupe contiennent `manage_roles` ou `manage_webhooks`, ALORS `core` doit répondre `422 validation_failed`.
- **Rôles d'un groupe :** SI un membre appelle `PUT /spaces/{id}/members/{user_id}/roles` sur un groupe, ALORS `core` doit répondre `404 not_found`.
- **E05-REQ-05 — Action sans droit :** SI un membre de groupe exclut, retire un message ou ajoute un membre sans le droit demandé, ALORS `core` doit répondre `403 permission_denied`.
- **Exclusion par droit :** QUAND un détenteur de `kick_members` exclut un membre d'un groupe, `core` doit suivre le chemin `exclude` de E03, livraisons et audit compris.
- **E05-REQ-64 — Retrait par droit :** QUAND un détenteur de `manage_messages` retire un message d'un groupe, `core` doit suivre le chemin de retrait de E03 (AD-41).
- **E05-REQ-21 — Rang supérieur :** SI un détenteur de `kick_members` exclut un membre qui a un droit en propre, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-22 — Sommet intouchable :** SI un membre exclut l'admin ou règle ses droits en propre, ALORS `core` doit répondre `403 permission_denied`.
- **E05-REQ-24 — Droits détenus :** QUAND l'admin accorde un droit en propre, `core` doit l'accepter, car l'admin détient chaque droit du groupe.
- **E05-REQ-25 — Soi-même :** SI l'admin règle ses propres droits ou s'exclut, ALORS `core` doit répondre `422 cannot_target_self`.
- **E05-REQ-09 — Droits visibles :** QUAND `core` a commité un changement de droits en propre ou de `add_policy`, `core` doit livrer `space.updated` avec `my_permissions` et `my_rank` à chaque membre touché.
- **E05-REQ-66 — Action journalisée (INV-8) :** QUAND un changement de droits en propre aboutit dans un groupe, `core` doit écrire `member.permissions_changed` au journal dans la même transaction.

## Invariants & Boundaries

- Binding invariants: `INV-1` (autorisation côté backend), `INV-8` (journal) ; AD-40 amendé par AD-58, AD-41, AD-42.
- Must not change: tests de E03 sur l'admin (réglages, images, transfert, exclusion, retrait, `add_policy`) verts sans changement ; transfert du rôle d'admin réservé à l'admin.
- Hors story : muet et bannissement dans un groupe (story 4) ; signalement dans un groupe (story 5). Le retrait n'applique pas la hiérarchie (contrat, `permissions.hierarchy`).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E05-REQ-18, E05-REQ-09 | A, admin, accorde `kick_members` à B | `200` ; B reçoit `space.updated`, `my_rank` = 1 | `cargo test -p core` |
| Exclusion par droit | B exclut C, sans droit en propre | `204` ; `member.left` aux restants ; `space.removed` à C ; `member.excluded` au journal | `cargo test -p core` |
| E05-REQ-21 | B exclut D, qui a `view_audit_log` | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-19 | B accorde un droit à C | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-20 | A accorde `manage_roles` | `422 validation_failed` | `cargo test -p core` |
| E05-REQ-03 | `add_policy = admin_only` ; C ajoute un ami | `403 permission_denied` ; avec `invite_members` en propre : `201` | `cargo test -p core` |
| Retrait par droit | B, avec `manage_messages`, retire un message de C | `204` ; message `removed` ; `message.removed` au journal | `cargo test -p core` |
| E05-REQ-22 | B exclut A | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-04 | A, admin | `my_permissions` = huit droits ; `my_rank` `null` | `cargo test -p core` |
| E05-REQ-05 | C, sans droit, exclut D | `403 permission_denied` | `cargo test -p core` |
| E05-REQ-24 | A accorde `ban_members` à B | `200` | `cargo test -p core` |
| E05-REQ-25 | A règle ses propres droits | `422 cannot_target_self` | `cargo test -p core` |
| Rôles d'un groupe | `PUT …/roles` sur un groupe | `404 not_found` | `cargo test -p core` |
| E05-REQ-66 | changement de droits en propre | `member.permissions_changed`, `details.permissions` | `cargo test -p core` |

Verify: sur la pile `compose`, avec `curl` : A, admin d'un groupe, accorde `kick_members` à B ; B exclut C et reçoit `204` ; B exclut D, qui a un droit en propre, et reçoit `403` ; B accorde un droit et reçoit `403` ; A accorde `manage_roles` et reçoit `422 validation_failed`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/epic-droits-et-moderation-manuelle.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md (AD-58, AD-59)
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-40, AD-41, AD-42)
