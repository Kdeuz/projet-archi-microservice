import { ApiError, NetworkError, type Category, type Channel, type ChannelRead, type ServerLayout } from './api.ts';
import { messageErrorText } from './dm.ts';
import { NETWORK_TEXT } from './friends.ts';

export const INVITE_AGES: { value: number | null; label: string; default?: boolean }[] = [
  { value: 1800, label: '30 minutes' },
  { value: 3600, label: '1 heure' },
  { value: 21600, label: '6 heures' },
  { value: 43200, label: '12 heures' },
  { value: 86400, label: '1 jour', default: true },
  { value: 604800, label: '7 jours' },
  { value: null, label: 'Jamais' },
];

export const INVITE_USES: { value: number | null; label: string; default?: boolean }[] = [
  { value: null, label: 'Sans limite', default: true },
  { value: 1, label: '1' },
  { value: 5, label: '5' },
  { value: 10, label: '10' },
  { value: 25, label: '25' },
  { value: 50, label: '50' },
  { value: 100, label: '100' },
];

export const INVITE_AGE_DEFAULT = 86400;
export const INVITE_USES_DEFAULT: number | null = null;

export const inviteUrl = (origin: string, code: string): string => `${origin}/invite/${code}`;

/** Code d'un chemin `/invite/<code>` (12 caractères `[A-Za-z0-9]`), sinon `null`. */
export function inviteCode(pathname: string): string | null {
  const m = /^\/invite\/([A-Za-z0-9]{12})$/.exec(pathname);
  return m ? m[1] : null;
}

export interface ChannelGroup {
  category: Category | null;
  channels: Channel[];
}

const byPosition = <T extends { position: number }>(list: T[]): T[] => [...list].sort((a, b) => a.position - b.position);

/** Salons hors catégorie d'abord (groupe omis s'il est vide), puis les catégories par position. */
export function channelGroups(layout: ServerLayout): ChannelGroup[] {
  const out: ChannelGroup[] = [];
  const loose = byPosition(layout.channels.filter((c) => c.category_id === null));
  if (loose.length) out.push({ category: null, channels: loose });
  for (const category of byPosition(layout.categories)) {
    out.push({ category, channels: byPosition(layout.channels.filter((c) => c.category_id === category.category_id)) });
  }
  return out;
}

/** `message.created` monte `seq`, `read_marker.updated` monte `last_read_seq` ; même tableau si rien ne change. */
export function applyChannelFrame(reads: ChannelRead[], frame: { type: string; data: Record<string, unknown> }): ChannelRead[] {
  const id = frame.data.conversation_id;
  let field: 'seq' | 'last_read_seq';
  let value: unknown;
  if (frame.type === 'message.created') {
    field = 'seq';
    value = frame.data.seq;
  } else if (frame.type === 'read_marker.updated') {
    field = 'last_read_seq';
    value = frame.data.last_read_seq;
  } else return reads;
  if (typeof value !== 'number') return reads;
  const i = reads.findIndex((r) => r.conversation_id === id);
  if (i < 0 || value <= reads[i][field]) return reads;
  const next = [...reads];
  next[i] = { ...reads[i], [field]: value };
  return next;
}

/** Identifiant d'espace d'une trame : `space_id`, `space.space_id` ou `member.space_id`. */
export function frameSpaceId(data: Record<string, unknown>): string | undefined {
  const sub = (k: string) => (data[k] as { space_id?: unknown } | undefined)?.space_id;
  const v = data.space_id ?? sub('space') ?? sub('member');
  return typeof v === 'string' ? v : undefined;
}

/** Première lettre en capitale, `?` si le nom est vide. */
export function initial(name: string | null | undefined): string {
  const c = [...(name ?? '').trim()][0];
  return c ? c.toLocaleUpperCase() : '?';
}

export function serverErrorText(e: unknown): string {
  if (e instanceof NetworkError) return NETWORK_TEXT;
  if (e instanceof ApiError) {
    switch (e.code) {
      case 'validation_failed': return 'Le nom doit faire 1 à 100 caractères.';
      case 'server_limit_reached': return "Tu es déjà dans 100 serveurs.";
      case 'space_full': return 'Ce serveur est complet.';
      case 'invite_expired': return "Ce lien a expiré ou n'est plus valide.";
    }
    if (e.status === 404) return "Ce lien d'invitation n'existe pas.";
  }
  return messageErrorText(e);
}

/** Texte d'erreur du formulaire de lien (`Inviter`). */
export function inviteErrorText(e: unknown): string {
  if (e instanceof ApiError) {
    if (e.code === 'validation_failed') return 'Choix refusé. Réessaie.';
    if (e.status === 404) return "Ce serveur n'existe plus.";
  }
  return e instanceof NetworkError ? NETWORK_TEXT : messageErrorText(e);
}

export const PENDING_KEY = 'racconnect.invite';

interface Store {
  getItem(k: string): string | null;
  setItem(k: string, v: string): void;
  removeItem(k: string): void;
}

export const savePendingInvite = (store: Store, code: string): void => store.setItem(PENDING_KEY, code);

/** Lu puis effacé : un code n'est jamais repris deux fois. */
export function takePendingInvite(store: Store): string | null {
  const v = store.getItem(PENDING_KEY);
  if (v === null) return null;
  store.removeItem(PENDING_KEY);
  return inviteCode('/invite/' + v) ? v : null;
}
