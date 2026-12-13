import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError } from './api.ts';
import { actionErrorText, frameEffect, normalizeUsername, presenceLabel, requestErrorText, sentText } from './friends.ts';
import { usernameError } from './validation.ts';

const err = (status: number, code: string, retry: number | null = null) => new ApiError(status, code, [], retry, false);

test('normalizeUsername', () => assert.equal(normalizeUsername('  Lea.K '), 'lea.k'));

test('presenceLabel', () => {
  assert.equal(presenceLabel('online'), 'En ligne');
  assert.equal(presenceLabel('away'), 'Absent');
  assert.equal(presenceLabel('dnd'), 'Ne pas déranger');
  assert.equal(presenceLabel('offline'), 'Hors ligne');
  assert.equal(presenceLabel(null), 'Présence inconnue');
});

test('requestErrorText suit la matrice', () => {
  assert.equal(requestErrorText(err(404, 'not_found')), 'Aucun compte ne porte ce pseudo.');
  assert.equal(requestErrorText(err(422, 'cannot_target_self')), "Tu ne peux pas t'ajouter toi-même.");
  assert.equal(requestErrorText(err(409, 'already_friends')), 'Vous êtes déjà amis.');
  assert.equal(requestErrorText(err(409, 'request_pending')), 'Ta demande attend déjà une réponse.');
  assert.equal(requestErrorText(err(403, 'friend_request_refused')), "Tu bloques ce compte. Débloque-le d'abord.");
  assert.equal(requestErrorText(err(429, 'rate_limited', 12)), 'Trop de tentatives. Réessaie dans 12 s.');
  assert.equal(requestErrorText(new NetworkError()), 'Connexion impossible. Vérifie ton réseau et réessaie.');
  assert.equal(requestErrorText(err(500, 'internal')), 'Une erreur est survenue. Réessaie.');
});

test('actionErrorText : demande périmée', () => {
  assert.equal(actionErrorText(err(404, 'not_found')), "Cette demande n'existe plus.");
  assert.equal(actionErrorText(err(404, 'not_found'), 'other'), null);
  assert.equal(actionErrorText(new NetworkError()), 'Connexion impossible. Vérifie ton réseau et réessaie.');
});

test('sentText', () => {
  assert.equal(sentText('x', 'requested'), 'Demande envoyée à x.');
  assert.equal(sentText('x', 'accepted'), 'x et toi êtes maintenant amis.');
});

test('frameEffect', () => {
  const list = [
    { user_id: 'a', username: 'a', avatar_file_id: null, presence: 'online' as const, since: '' },
    { user_id: 'b', username: 'b', avatar_file_id: null, presence: 'online' as const, since: '' },
  ];
  for (const type of ['friendship.updated', 'block.updated', 'presence.self']) {
    assert.equal(frameEffect({ type, data: {} }, list), 'reload');
  }
  const out = frameEffect({ type: 'presence.updated', data: { user_id: 'b', status: 'offline' } }, list);
  assert.deepEqual(out, [list[0], { ...list[1], presence: 'offline' }]);
  assert.deepEqual(frameEffect({ type: 'presence.updated', data: { user_id: 'z', status: 'away' } }, list), list);
  assert.equal(frameEffect({ type: 'message.created', data: {} }, list), null);
});

test('pseudo saisi : normalisé puis validé', () => {
  assert.equal(usernameError(normalizeUsername('  Lea.K ')), null);
  assert.notEqual(usernameError(normalizeUsername('a b')), null);
});
