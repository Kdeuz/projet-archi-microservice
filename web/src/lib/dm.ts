import { ApiError, NetworkError, type Conversation, type Message } from './api.ts';
import { NETWORK_TEXT } from './friends.ts';

/** Sort d'une trame de seq `s`, dernier seq vu `v`. */
export function seqAction(v: number, s: number): 'ignore' | 'apply' | 'resync' {
  if (s <= v) return 'ignore';
  return s === v + 1 ? 'apply' : 'resync';
}

/** Garde par `id` l'état au plus grand `last_change_seq`, trié par `seq`. */
export function merge(list: Message[], incoming: Message[]): Message[] {
  const byId = new Map(list.map((m) => [m.id, m]));
  for (const m of incoming) {
    const old = byId.get(m.id);
    if (!old || m.last_change_seq >= old.last_change_seq) byId.set(m.id, m);
  }
  return [...byId.values()].sort((a, b) => a.seq - b.seq);
}

export const dmConversations = (list: Conversation[]): Conversation[] => list.filter((c) => c.kind === 'dm');

export function previewText(m: Message | null): string {
  if (!m) return '';
  if (m.state === 'removed') return 'Message retiré';
  return m.state === 'deleted' || m.content === null ? 'Message supprimé' : m.content;
}

export function messageErrorText(e: unknown): string {
  if (e instanceof NetworkError) return NETWORK_TEXT;
  if (e instanceof ApiError) {
    if (e.status === 429) return `Trop de tentatives. Réessaie dans ${e.retryAfter ?? 0} s.`;
    switch (e.code) {
      case 'message_empty': return 'Ton message est vide.';
      case 'message_too_long': return 'Ton message dépasse 2 000 caractères.';
      case 'dm_refused': return "Vous n'êtes plus amis : tu ne peux plus écrire ici.";
      case 'permission_denied': return "Seul l'admin du groupe peut faire ça.";
      case 'message_removed': return 'Ce message a été retiré.';
      case 'not_author':
      case 'message_deleted': return 'Ce message ne peut plus être modifié.';
    }
  }
  return 'Une erreur est survenue. Réessaie.';
}

export const DELETED_USER = 'Utilisateur supprimé';

/** Id du dernier message de `myId` lu par un autre utilisateur, sinon `null`. */
export function seenId(messages: Message[], markers: Map<string, number>, myId: string): string | null {
  const peer = Math.max(-1, ...[...markers].filter(([u]) => u !== myId).map(([, s]) => s));
  return messages.findLast((m) => m.author_id === myId && m.seq <= peer)?.id ?? null;
}
