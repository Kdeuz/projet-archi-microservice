import { ApiError, NetworkError, type Friend, type Presence } from './api.ts';

export const NETWORK_TEXT = 'Connexion impossible. Vérifie ton réseau et réessaie.';

export function normalizeUsername(v: string): string {
  return v.trim().toLowerCase();
}

export function presenceLabel(p: Presence | null): string {
  switch (p) {
    case 'online': return 'En ligne';
    case 'away': return 'Absent';
    case 'dnd': return 'Ne pas déranger';
    case 'offline': return 'Hors ligne';
    default: return 'Présence inconnue';
  }
}

/** Texte d'erreur d'une demande d'ami ou d'une action de liste. */
export function requestErrorText(e: unknown): string {
  if (e instanceof NetworkError) return NETWORK_TEXT;
  if (e instanceof ApiError) {
    switch (e.code) {
      case 'not_found': return e.status === 404 ? 'Aucun compte ne porte ce pseudo.' : 'Une erreur est survenue. Réessaie.';
      case 'cannot_target_self': return "Tu ne peux pas t'ajouter toi-même.";
      case 'already_friends': return 'Vous êtes déjà amis.';
      case 'request_pending': return 'Ta demande attend déjà une réponse.';
      case 'friend_request_refused': return "Tu bloques ce compte. Débloque-le d'abord.";
      case 'rate_limited':
        return e.retryAfter !== null
          ? `Trop de tentatives. Réessaie dans ${e.retryAfter} s.`
          : 'Trop de tentatives. Réessaie dans un instant.';
    }
    if (e.status === 429) return `Trop de tentatives. Réessaie dans ${e.retryAfter ?? 0} s.`;
  }
  return 'Une erreur est survenue. Réessaie.';
}

/**
 * Texte d'erreur d'une action de ligne. `request` : accepter, refuser, annuler une demande.
 * Un 404 sur retirer, bloquer ou débloquer ne montre rien : la recharge affiche l'état réel.
 */
export function actionErrorText(e: unknown, kind: 'request' | 'other' = 'request'): string | null {
  if (e instanceof ApiError && e.status === 404) return kind === 'request' ? "Cette demande n'existe plus." : null;
  if (e instanceof ApiError && e.status === 429) return requestErrorText(e);
  return e instanceof NetworkError ? NETWORK_TEXT : 'Une erreur est survenue. Réessaie.';
}

export function sentText(name: string, status: string): string {
  return status === 'accepted' ? `${name} et toi êtes maintenant amis.` : `Demande envoyée à ${name}.`;
}

/** Effet d'une trame serveur sur la liste d'amis : recharger, nouvelle liste, ou rien. */
export function frameEffect(frame: { type: string; data: Record<string, unknown> }, list: Friend[]): 'reload' | Friend[] | null {
  switch (frame.type) {
    case 'friendship.updated':
    case 'block.updated':
    case 'presence.self':
      return 'reload';
    case 'presence.updated': {
      const { user_id, status } = frame.data as { user_id: string; status: Presence | null };
      return list.map((x) => (x.user_id === user_id ? { ...x, presence: status } : x));
    }
    default:
      return null;
  }
}
