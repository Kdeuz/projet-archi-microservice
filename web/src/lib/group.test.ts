import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError, type Member, type Message, type Space } from './api.ts';
import { authorLabel, groupErrorText, groupTitle, memberName, seenBy, typingText } from './group.ts';

const mem = (user_id: string, username: string | null, nickname: string | null = null) =>
  ({ user_id, username, nickname }) as Member;
const members = [mem('a', 'lea'), mem('b', 'tom', 'Tommy'), mem('c', null)];
const space = (name: string | null) => ({ name }) as Space;

test('memberName', () => {
  assert.equal(memberName(members, 'a'), 'lea');
  assert.equal(memberName(members, 'b'), 'Tommy');
  assert.equal(memberName(members, null), 'Utilisateur supprimé');
  assert.equal(memberName(members, 'c'), 'Utilisateur supprimé');
  assert.equal(memberName(members, 'zz'), 'Ancien membre');
});

test('authorLabel', () => {
  const m = (author_id: string | null) => ({ author_id }) as Message;
  assert.equal(authorLabel(m('a'), 'a', members), null);
  assert.equal(authorLabel(m('b'), 'a', members), 'Tommy');
  assert.equal(authorLabel(m(null), 'a', null), 'Utilisateur supprimé');
  assert.equal(authorLabel(m('b'), 'a', null), null);
});

test('groupTitle', () => {
  assert.equal(groupTitle(space('Les amis'), members, 'a'), 'Les amis');
  assert.equal(groupTitle(space(null), members, 'a'), 'Tommy');
  assert.equal(groupTitle(space(null), [mem('a', 'lea')], 'a'), 'Groupe');
});

test('seenBy : exclut l\'auteur, compare seq', () => {
  const m = { author_id: 'a', seq: 5 } as Message;
  const markers = new Map([['a', 9], ['b', 5], ['c', 4]]);
  assert.equal(seenBy(markers, m), 1);
  assert.equal(seenBy(new Map(), m), 0);
});

test('typingText', () => {
  assert.equal(typingText([]), '');
  assert.equal(typingText(['lea']), "lea est en train d'écrire…");
  assert.equal(typingText(['lea', 'tom']), "lea, tom sont en train d'écrire…");
});

test('groupErrorText', () => {
  const e = (status: number, code: string, ra: number | null = null) => new ApiError(status, code, [], ra, false);
  assert.match(groupErrorText(new NetworkError()), /Connexion impossible/);
  assert.equal(groupErrorText(e(403, 'member_add_refused')), "Une des personnes choisies n'est plus ton amie.");
  assert.match(groupErrorText(e(422, 'validation_failed')), /100 caractères/);
  assert.equal(groupErrorText(e(429, 'rate_limited', 3)), 'Trop de tentatives. Réessaie dans 3 s.');
});

import { activeTypers, bumpMarker, homeFrameEffect, pickState, readDue, typingDue } from './group.ts';

test('pickState : bornes 1 à 9', () => {
  assert.deepEqual(pickState(0), { canSubmit: false, full: false });
  assert.deepEqual(pickState(1), { canSubmit: true, full: false });
  assert.deepEqual(pickState(8), { canSubmit: true, full: false });
  assert.deepEqual(pickState(9), { canSubmit: true, full: true });
  assert.equal(pickState(10).canSubmit, false);
});

test('readDue', () => {
  assert.equal(readDue(true, 5, 4), true);
  assert.equal(readDue(true, 5, 5), false);
  assert.equal(readDue(false, 5, 0), false);
});

test('typingDue : 3 s', () => {
  assert.equal(typingDue(2999, 0), false);
  assert.equal(typingDue(3000, 0), true);
});

test('activeTypers : échéance strictement future', () => {
  const t = new Map([['a', 100], ['b', 99], ['c', 101]]);
  assert.deepEqual(activeTypers(t, 100), ['c']);
  assert.deepEqual(activeTypers(new Map(), 0), []);
});

test('bumpMarker : maximum gardé', () => {
  const m = new Map<string, number>();
  assert.equal(bumpMarker(m, 'a', 0), true);
  assert.equal(bumpMarker(m, 'a', 3), true);
  assert.equal(bumpMarker(m, 'a', 2), false);
  assert.equal(bumpMarker(m, 'a', 3), false);
  assert.equal(m.get('a'), 3);
});

test('homeFrameEffect', () => {
  assert.deepEqual(homeFrameEffect('space.removed', { space_id: 's' }, 's'), { close: true, reload: 'all' });
  assert.deepEqual(homeFrameEffect('space.removed', { space_id: 'x' }, 's'), { close: false, reload: 'all' });
  assert.deepEqual(homeFrameEffect('space.removed', { space_id: 's' }, undefined), { close: false, reload: 'all' });
  for (const t of ['presence.self', 'space.updated', 'member.left', 'member.updated'])
    assert.equal(homeFrameEffect(t, {}, 's').reload, 'all');
  for (const t of ['message.created', 'message.updated']) assert.deepEqual(homeFrameEffect(t, {}, 's'), { close: false, reload: 'convs' });
  assert.deepEqual(homeFrameEffect('typing.started', {}, 's'), { close: false, reload: null });
});
