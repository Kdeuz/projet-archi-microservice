import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError, type Conversation, type Message } from './api.ts';
import { dmConversations, merge, messageErrorText, previewText, seenId, seqAction } from './dm.ts';

const msg = (id: string, seq: number, change = seq, content: string | null = id): Message => ({
  id, conversation_id: 'c', seq, last_change_seq: change, author_id: 'a',
  state: content === null ? 'deleted' : 'sent', content, created_at: '', edited_at: null, deleted_at: null,
});

test('seqAction', () => {
  assert.equal(seqAction(5, 5), 'ignore');
  assert.equal(seqAction(5, 3), 'ignore');
  assert.equal(seqAction(5, 6), 'apply');
  assert.equal(seqAction(5, 8), 'resync');
});

test('merge : ajout, ordre, remplacement, état plus ancien ignoré', () => {
  const l = merge([msg('b', 2)], [msg('c', 3), msg('a', 1)]);
  assert.deepEqual(l.map((m) => m.id), ['a', 'b', 'c']);
  const r = merge(l, [msg('b', 2, 9, 'neuf')]);
  assert.equal(r[1].content, 'neuf');
  const old = merge(r, [msg('b', 2, 4, 'vieux')]);
  assert.equal(old[1].content, 'neuf');
});

test('dmConversations et previewText', () => {
  const c = (kind: string) => ({ kind }) as Conversation;
  assert.equal(dmConversations([c('dm'), c('group')]).length, 1);
  assert.equal(previewText(null), '');
  assert.equal(previewText(msg('a', 1)), 'a');
  assert.equal(previewText(msg('a', 1, 1, null)), 'Message supprimé');
  assert.equal(previewText({ ...msg('a', 1, 1, null), state: 'removed' }), 'Message retiré');
});

test('messageErrorText', () => {
  const e = (status: number, code: string, ra: number | null = null) => new ApiError(status, code, [], ra, false);
  assert.match(messageErrorText(new NetworkError()), /Connexion impossible/);
  assert.equal(messageErrorText(e(422, 'message_empty')), 'Ton message est vide.');
  assert.equal(messageErrorText(e(422, 'message_too_long')), 'Ton message dépasse 2 000 caractères.');
  assert.match(messageErrorText(e(403, 'dm_refused')), /plus amis/);
  assert.equal(messageErrorText(e(403, 'not_author')), 'Ce message ne peut plus être modifié.');
  assert.equal(messageErrorText(e(403, 'permission_denied')), "Seul l'admin du groupe peut faire ça.");
  assert.equal(messageErrorText(e(409, 'message_removed')), 'Ce message a été retiré.');
  assert.equal(messageErrorText(e(409, 'message_deleted')), 'Ce message ne peut plus être modifié.');
  assert.equal(messageErrorText(e(429, 'rate_limited', 12)), 'Trop de tentatives. Réessaie dans 12 s.');
  assert.equal(messageErrorText(e(500, 'x')), 'Une erreur est survenue. Réessaie.');
});

test('seenId', () => {
  const mine = (id: string, seq: number) => ({ ...msg(id, seq), author_id: 'a' });
  const his = (id: string, seq: number) => ({ ...msg(id, seq), author_id: 'b' });
  const list = [mine('m1', 1), his('h2', 2), mine('m3', 3), mine('m5', 5)];
  assert.equal(seenId(list, new Map(), 'a'), null);
  assert.equal(seenId(list, new Map([['b', 0]]), 'a'), null);
  assert.equal(seenId(list, new Map([['b', 2]]), 'a'), 'm1');
  assert.equal(seenId(list, new Map([['b', 4]]), 'a'), 'm3');
  assert.equal(seenId(list, new Map([['b', 9]]), 'a'), 'm5');
  assert.equal(seenId(list, new Map([['a', 9]]), 'a'), null);
});
