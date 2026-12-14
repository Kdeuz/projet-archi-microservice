import { ApiError, NetworkError, type Presence } from './api.ts';
import { NETWORK_TEXT } from './friends.ts';

export const PRESENCES: Presence[] = ['online', 'away', 'dnd', 'offline'];

const COLORS: Record<Presence, string> = {
  online: 'var(--success)', away: 'var(--warn)', dnd: 'var(--danger)', offline: 'var(--muted)',
};

/** Jeton de couleur de la pastille ; transparent si la présence est inconnue. */
export function presenceColor(p: Presence | null): string {
  return p ? COLORS[p] ?? 'transparent' : 'transparent';
}

const isPresence = (v: unknown): v is Presence => typeof v === 'string' && (PRESENCES as string[]).includes(v);

/** État de l'utilisateur d'une trame `presence.self`, ou `null` si la trame est autre ou mal formée. */
export function selfPresence(frame: { type: string; data?: Record<string, unknown> }): { chosen: Presence; effective: Presence } | null {
  if (frame.type !== 'presence.self' || !frame.data) return null;
  const { chosen, effective } = frame.data;
  return isPresence(chosen) && isPresence(effective) ? { chosen, effective } : null;
}

/** Texte d'erreur du choix d'état ; `null` en 401 (gestionnaire de session perdue). */
export function presenceErrorText(e: unknown): string | null {
  if (e instanceof ApiError && e.status === 401) return null;
  if (e instanceof NetworkError) return NETWORK_TEXT;
  return 'Une erreur est survenue. Réessaie.';
}
