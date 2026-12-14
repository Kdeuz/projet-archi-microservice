import { ApiError, NetworkError, type Member, type Message, type Space } from './api.ts';
import { NETWORK_TEXT } from './friends.ts';
import { DELETED_USER, messageErrorText } from './dm.ts';

const display = (m: Member) => m.nickname ?? m.username ?? '';

/** Nom d'un auteur : pseudo, sinon nom de compte ; `null` : compte supprimé ; hors membres : ancien membre. */
export function memberName(members: Member[], authorId: string | null): string {
  if (authorId === null) return DELETED_USER;
  const m = members.find((x) => x.user_id === authorId);
  return m ? display(m) || DELETED_USER : 'Ancien membre';
}

/** Ligne d'auteur : groupe (`members` non nul) → nom ; MP → « Utilisateur supprimé » si auteur nul ; sinon `null`. */
export function authorLabel(m: Message, myId: string, members: Member[] | null): string | null {
  if (m.author_id === myId) return null;
  if (members) return memberName(members, m.author_id);
  return m.author_id === null ? DELETED_USER : null;
}

/** Titre d'un groupe : son nom, sinon les noms des autres membres. */
export function groupTitle(space: Space, members: Member[], myId: string): string {
  if (space.name) return space.name;
  const names = members.filter((m) => m.user_id !== myId).map(display).filter(Boolean);
  return names.length ? names.join(', ') : 'Groupe';
}

/** Membres autres que l'auteur ayant lu au moins ce message. */
export const seenBy = (markers: Map<string, number>, m: Message): number =>
  [...markers].filter(([u, s]) => u !== m.author_id && s >= m.seq).length;

export function typingText(names: string[]): string {
  if (names.length === 0) return '';
  return `${names.join(', ')} ${names.length === 1 ? 'est' : 'sont'} en train d'écrire…`;
}

export function groupErrorText(e: unknown): string {
  if (e instanceof NetworkError) return NETWORK_TEXT;
  if (e instanceof ApiError) {
    switch (e.code) {
      case 'member_add_refused': return "Une des personnes choisies n'est plus ton amie.";
      case 'validation_failed': return 'Vérifie le nom (100 caractères au plus) et le nombre d\'amis (1 à 9).';
    }
  }
  return messageErrorText(e);
}

export const pickState = (count: number) => ({ canSubmit: count >= 1 && count <= 9, full: count >= 9 });

/** Lecture due : onglet visible, V plus grand que le dernier envoi. */
export const readDue = (visible: boolean, v: number, lastRead: number): boolean =>
  visible && v > lastRead;

export const typingDue = (now: number, lastSent: number): boolean => now - lastSent >= 3000;

export const activeTypers = (typers: Map<string, number>, now: number): string[] =>
  [...typers].filter(([, until]) => until > now).map(([u]) => u);

/** Garde le maximum par membre ; vrai si la valeur a changé. */
export function bumpMarker(markers: Map<string, number>, user: string, seq: number): boolean {
  if (seq > (markers.get(user) ?? -1)) {
    markers.set(user, seq);
    return true;
  }
  return false;
}

export function homeFrameEffect(
  type: string,
  data: Record<string, unknown>,
  openSpaceId: string | undefined,
): { close: boolean; reload: 'all' | 'convs' | null } {
  const close = type === 'space.removed' && openSpaceId !== undefined && data.space_id === openSpaceId;
  let reload: 'all' | 'convs' | null = null;
  if (type === 'presence.self' || type.startsWith('space.') || type.startsWith('member.')) reload = 'all';
  else if (type === 'message.created' || type === 'message.updated') reload = 'convs';
  return { close, reload };
}
