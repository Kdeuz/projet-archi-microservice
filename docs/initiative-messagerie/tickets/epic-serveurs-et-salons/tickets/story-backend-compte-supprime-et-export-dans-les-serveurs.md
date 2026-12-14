---
id: 5
type: story
title: "Backend : compte supprimé et export dans les serveurs"
parent: epic-serveurs-et-salons
covers: [E04-REQ-40, E04-REQ-56, E04-REQ-57, E04-REQ-58, E04-REQ-59, E04-REQ-60, E04-REQ-61, E01-REQ-36, E01-REQ-42]
okrs: []
invariants: [INV-8]
context: [docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md, docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md, docs/adr/ADR-0005-consommateur-sans-perte.md]
after: [4]
refined: true
hitl: false
risk: high
---

# Backend : compte supprimé et export dans les serveurs

## Description

Un compte supprimé quitte chacun de ses serveurs. Le membre entré le plus tôt succède au propriétaire, et un serveur dont le compte était le seul membre disparaît ; les liens du compte restent valides. L'export d'un utilisateur contient ses appartenances aux serveurs et ses liens. La story réutilise la suppression du serveur (story 3) et la règle de départ (story 4).

## Requirements

Consommateur `identity.user.deleted`, ordre des verrous : [arch-epic, Component and state flows](../arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md#component-and-state-flows) (Suppression d'un compte) et [arch-epic de E03](../../epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md) (AD-39). Parts d'export : [contract.yaml](../arch-epic-serveurs-et-salons/contract.yaml) (`export_parts`).

Compte supprimé

- **E04-REQ-56 — Compte supprimé :** QUAND `core` consomme `identity.user.deleted`, `core` doit retirer le compte de chaque serveur, propriétaire compris, sans refus `owner_cannot_leave`.
- **Départ livré :** QUAND `core` a retiré un compte supprimé d'un serveur, `core` doit livrer `member.left` aux membres restants.
- **E04-REQ-57 — Succession :** QUAND le compte supprimé est propriétaire, `core` doit d'abord donner le rôle au membre au `joined_at` le plus ancien, puis au plus petit `user_id`.
- **Succession livrée :** QUAND `core` a commité une succession, `core` doit livrer `space.updated` aux membres restants.
- **Succession hors journal :** QUAND `core` désigne un successeur, `core` doit laisser `audit_log` inchangé.
- **E04-REQ-58 — Serveur vide :** QUAND le compte supprimé est le seul membre d'un serveur, `core` doit supprimer ce serveur.
- **E04-REQ-40 — Images d'un serveur vide :** QUAND `core` supprime un serveur vide, `core` doit écrire `core.file.released` pour sa photo et son fond dans la même transaction.
- **E04-REQ-59 — Liens d'un compte supprimé :** QUAND `core` traite un compte supprimé, `core` doit passer à `null` le `creator_id` de ses liens et les garder valides.
- **E01-REQ-42 — Messages anonymisés :** QUAND un compte est supprimé, `core` doit garder ses messages de salon avec `author_id` à `null`.
- **E01-REQ-42 — Journal anonymisé :** QUAND un compte est supprimé, `core` doit remplacer son identifiant par un pseudonyme dans chaque ligne `owner.transferred`.
- **Rejeu :** QUAND `core` consomme deux fois le même `identity.user.deleted`, `core` doit laisser l'état du second passage égal à celui du premier.

Export

- **E04-REQ-60 — Export des appartenances :** QUAND `core` produit la part `core.memberships`, `core` doit y inclure chaque serveur de l'utilisateur, avec `kind` et `is_owner`.
- **E04-REQ-61 — Export des liens :** QUAND `core` produit l'export d'un utilisateur, `core` doit livrer la part `core.invites` avec chaque lien qu'il a créé.
- **E01-REQ-36 — Part attendue :** QUAND `identity` assemble un export, `identity` doit attendre la part `core.invites` avec les autres parts `core.*`.

## Invariants & Boundaries

- Binding invariants: `INV-8` (journal d'audit : identifiant du compte supprimé remplacé par un pseudonyme) ; AD-34, AD-39, AD-46, AD-48.
- Must not change: suppression d'un compte dans les MP (E02) et dans les groupes (E03) ; colonnes des parts d'export de E02 et E03.
- Hors story : suppression d'un serveur par son propriétaire (story 3) ; départ volontaire (story 4).

## Verification

| Case / ID | Input / Condition | Expected Observable Output | Check Method |
| --- | --- | --- | --- |
| E04-REQ-56 | B, membre, supprime son compte | B absent des membres ; `member.left` aux restants | `cargo test -p core` |
| E04-REQ-57 | A, propriétaire, supprime son compte ; B et C entrés à la même seconde | membre au plus petit `user_id` propriétaire ; `space.updated` ; aucune ligne d'audit ajoutée | `cargo test -p core` |
| E04-REQ-58, E04-REQ-40 | D, seul membre de son serveur avec photo et fond, supprime son compte | serveur supprimé ; deux `core.file.released` | `cargo test -p core` |
| E04-REQ-59 | A a créé un lien, supprime son compte ; E accepte | `creator_id` `null` ; `201` | `cargo test -p core` |
| E01-REQ-42 | messages de A dans un salon | gardés, `author_id` `null` | `cargo test -p core` |
| E01-REQ-42, INV-8 | A a transféré le rôle, puis supprime son compte | aucun identifiant de A dans `audit_log` | `cargo test -p core` |
| E01-REQ-36 | `identity` assemble un export | archive close après réception de `core.invites` | `cargo test -p identity` |
| Rejeu | même événement consommé deux fois | état identique, aucune erreur | `cargo test -p core` |
| Concurrence | suppression du compte et envoi dans le serveur, concurrents | aucun interblocage | `cargo test -p core` |
| E04-REQ-60, E04-REQ-61 | export de B, membre d'un serveur, créateur d'un lien | `core.memberships` avec le serveur ; `core.invites` avec le lien | `cargo test -p core`, `cargo test -p identity` |

Verify: sur la pile `compose`, avec `curl` : A, propriétaire d'un serveur avec B et C, supprime son compte ; le membre entré le plus tôt devient propriétaire, les messages de A restent avec `author_id` `null`, ses liens restent acceptables ; D, seul membre de son serveur, supprime son compte et le serveur disparaît ; un export de B contient `core.memberships` avec ses serveurs et `core.invites`. `cargo test --workspace` est vert.

## References

- parent — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/epic-serveurs-et-salons.md, section Requirements
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/arch-epic-serveurs-et-salons.md (AD-46, AD-48), section Component and state flows
- architecture — docs/initiative-messagerie/tickets/epic-serveurs-et-salons/arch-epic-serveurs-et-salons/contract.yaml, section export_parts
- architecture — docs/initiative-messagerie/tickets/epic-groupes-prives/arch-epic-groupes-prives/arch-epic-groupes-prives.md (AD-39)
- architecture — docs/initiative-messagerie/tickets/epic-amis-et-mp/arch-epic-amis-et-mp/arch-epic-amis-et-mp.md (AD-34)
- adr — docs/adr/ADR-0005-consommateur-sans-perte.md

## Notes

- Vérification au-delà des critères (risque élevé) : la suppression d'un compte membre de 100 serveurs se termine sans interblocage avec des envois concurrents, verrous pris par `id` croissant (AD-39).
- Après la story 4.1, la suppression du compte du propriétaire retire sa ligne members sans succession : servers.owner_id désigne un non-membre tant que la succession (E04-REQ-57) manque.
