---
title: "ADR-0007 — Rang plancher des droits en propre"
template: decision-record
version: 1.4.0
category: decisions
status: final
created: "2026-12-15"
updated: "2026-12-15"
sources:
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md
  - docs/initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-roles-et-droits-dans-un-serveur-plan.md
  - docs/deferred-work.md
  - "code : services/core/src/permissions.rs, services/core/src/roles.rs (commit 33e3629)"
---

# ADR-0007 — Rang plancher des droits en propre

## Status

Accepted. Le porteur du produit a choisi le plancher fixe le 2026-12-15. Précise AD-59 de l'[arch-epic de E05](../initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md#ad-59--rôles-et-hiérarchie-par-position).

## Context

- AD-59 numérote les rôles d'un serveur de 1 à n. Un nouveau rôle prend la position 1 et décale les autres d'un cran (E05-REQ-10). Une suppression ramène d'un cran les rôles au-dessus.
- Le rang d'un membre vaut la plus haute position de ses rôles. Sans rôle, il vaut 1 avec un droit en propre, 0 sinon. Un acteur agit sur un membre de rang strictement inférieur (E05-REQ-21).
- `core` applique ces règles à la lettre : `permissions.rs` (`query`, calcul de `role_rank`) et `roles.rs` (`create_role`, `delete_role`).
- Effet constaté à la relecture de la story 5.1 : les positions bougent, le rang 1 des droits en propre ne bouge pas. Le détenteur du rôle le plus bas est à égalité avec un membre à droits en propre. Après une création, quel que soit son auteur, il le dépasse : il l'exclut, le rend muet, le bannit. Une suppression produit l'effet inverse.
- Un gestionnaire des rôles de rang 1 gagne ainsi, par une simple création, un pouvoir sur des membres qu'il n'atteignait pas.
- La story frontend 7 affiche l'ordre des rôles et lit `my_rank` : la règle doit être fixée avant elle.

## Decision drivers

1. Aucune création, suppression ou réordonnancement ne change la comparaison entre deux membres dont les rôles ne changent pas, sauf le réordonnancement du propriétaire.
2. E05-REQ-10 reste vrai : un gestionnaire des rôles crée un rôle, placé au rang le plus bas des rôles.
3. Le client calcule les mêmes comparaisons que `core` à partir de `role_ids`, `permissions` et des positions.
4. Le moins de code et de contrat touchés dans `core`, déjà fusionné.

## Options considered

| Option | Pour | Contre |
|---|---|---|
| A. Plancher fixe : rien < droits en propre seuls < tout rôle < sommet | Toute comparaison entre membres survit à une création ou une suppression. Une ligne de calcul et une comparaison changent. | Le détenteur du rôle le plus bas dépasse toujours un membre à droits en propre seuls : l'égalité de départ disparaît. `my_rank` d'un détenteur de rôle monte de 1. |
| B. Rang relatif : droits en propre au rang du rôle le plus bas | Garde l'égalité avec le rôle le plus bas. | Le rôle le plus bas change à chaque création : c'est le comportement actuel, le défaut reste. Ancrer à un rôle précis demande de stocker l'ancre, qui disparaît à la suppression du rôle. |
| C. Contrôle de hiérarchie à la création (sommet seul, ou rang minimal) | Aucun changement de rang. | Contredit E05-REQ-10. Une création par le propriétaire et toute suppression décalent encore les rangs. |
| D. Droits en propre comme départage : rang = (position max, droits en propre) | Règle le décalage. | Un droit en propre place un détenteur de rôle au-dessus des autres détenteurs du même rôle. |
| E. Ne rien changer | Aucun code. | Le défaut reste et la story 7 l'affiche. |

## Decision

`core` placera les droits en propre sur un plancher fixe, sous tous les rôles. Le rang d'un rôle vaut sa position plus 1. Le rang d'un membre de serveur vaut le plus haut rang de ses rôles. Sans rôle, il vaut 1 avec un droit en propre, 0 sinon. Le sommet ne change pas.

L'option A gagne sur le driver 1 : seules les options A et D le remplissent, et D crée un départage entre pairs que personne n'a demandé. Elle garde E05-REQ-10, E05-REQ-21 et E05-REQ-23 de l'epic tels quels : E05-REQ-23 parle déjà du rang d'un rôle, et un acteur règle un rôle de rang strictement inférieur au sien. Le rang de groupe ne change pas : un groupe n'a aucun rôle.

| Membre de serveur | Rang |
|---|---|
| sans rôle ni droit en propre | 0 |
| sans rôle, avec un droit en propre | 1 |
| plus haut rôle en position p | p + 1 |
| propriétaire | sommet (`my_rank` `null`) |

## Consequences

- Plus simple : une création ou une suppression de rôle ne change plus aucune comparaison entre membres. Le décalage des positions reste interne à l'ordre des rôles.
- Plus simple : le créateur d'un rôle règle et attribue toujours le rôle qu'il vient de créer, s'il détient un rôle. Un créateur à droits en propre seuls (rang 1) crée un rôle de rang 2 qu'il ne règle pas, comme avant.
- Changement visible : le détenteur du rôle le plus bas agit sur un membre à droits en propre seuls. Avant, ils étaient à égalité jusqu'à la première création.
- Changement de contrat : `my_rank` d'un détenteur de rôle vaut sa plus haute position plus 1. Le type `int | null` ne change pas. Le client compare le rang d'un rôle (`position + 1`) au rang d'un membre.
- Coût inchangé : une création ou une suppression change `my_rank` de chaque détenteur dont le rôle se décale, et `core` lui livre `space.updated`, comme avant (E05-REQ-09). À la mise en service, chaque détenteur de rôle voit son `my_rank` monter de 1.
- Code, dans une story backend de E05, avant la story frontend 7 :
  - `services/core/src/permissions.rs` : `role_rank` vaut `max(position) + 1` ; `Rank::manages_role` compare `position + 1` au rang.
  - `services/core/tests/roles.rs` : rangs attendus des détenteurs de rôle plus 1 ; nouveaux cas de la confirmation.

## Confirmation

- Un test crée un rôle quand B porte le rôle le plus bas et C a `kick_members` en propre : B agit sur C avant et après la création, C n'agit jamais sur B.
- Un test supprime un rôle sous celui de B : B agit toujours sur C.
- Un test vérifie `my_rank` = 2 pour le seul détenteur d'un rôle unique, et 1 pour un membre à droits en propre seuls.
- Cas frontière : un acteur de rang R règle un rôle de rang R - 1 (`200`) et ne règle pas un rôle de rang R (`403`).

## Links

- [Arch-epic de E05](../initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle.md) : AD-59, hiérarchie et calcul des droits.
- [Contrat de E05](../initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/arch-epic-droits-et-moderation-manuelle/contract.yaml) : `permissions.effective`, `hierarchy`.
- [Plan de la story 5.1](../initiative-messagerie/tickets/epic-droits-et-moderation-manuelle/tickets/story-backend-roles-et-droits-dans-un-serveur-plan.md) : constat de relecture.
