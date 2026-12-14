import { ApiError, NetworkError, type AccountExport } from './api.ts';
import { NETWORK_TEXT } from './friends.ts';

/** « 17 décembre 2026 à 17:05 ». */
export function formatDeadline(iso: string, timeZone?: string): string {
  return new Intl.DateTimeFormat('fr-FR', { dateStyle: 'long', timeStyle: 'short', timeZone }).format(new Date(iso));
}

/** Texte d'une ligne ; une ligne `ready` porte aussi le bouton « Télécharger ». */
export function exportStatusText(e: AccountExport, timeZone?: string): string {
  switch (e.status) {
    case 'requested':
    case 'assembling':
      return `En préparation. Prêt avant le ${formatDeadline(e.deadline_at, timeZone)}.`;
    case 'ready':
      return 'Prêt.';
    case 'failed':
      return 'Échec. Demande un nouvel export.';
    case 'expired':
      return 'Expiré.';
  }
}

export const inProgress = (list: AccountExport[]): boolean =>
  list.some((e) => e.status === 'requested' || e.status === 'assembling');

const GENERIC = 'Une erreur est survenue. Réessaie.';

/** Erreur de demande ou de téléchargement ; `null` : rien à afficher (`401`). */
export function exportErrorText(e: unknown): string | null {
  if (e instanceof NetworkError) return NETWORK_TEXT;
  if (e instanceof ApiError) {
    if (e.code === 'unauthenticated') return null;
    if (e.code === 'export_not_ready') return 'L’export n’est pas encore prêt.';
    if (e.code === 'export_unavailable') return 'Cet export n’est plus disponible. Demande un nouvel export.';
    if (e.code === 'rate_limited') return `Trop d’essais. Réessaie dans ${e.retryAfter ?? 60} s.`;
    return GENERIC;
  }
  return GENERIC;
}

/** `field` : le texte va sous le champ ; sinon dans une alerte. */
export function deleteErrorText(e: unknown): { field: boolean; text: string } | null {
  if (e instanceof NetworkError) return { field: false, text: NETWORK_TEXT };
  if (e instanceof ApiError) {
    if (e.code === 'unauthenticated') return null;
    if (e.code === 'password_incorrect') return { field: true, text: 'Mot de passe incorrect.' };
    if (e.code === 'rate_limited') return { field: false, text: `Trop d’essais. Réessaie dans ${e.retryAfter ?? 60} s.` };
    return { field: false, text: GENERIC };
  }
  return { field: false, text: GENERIC };
}
