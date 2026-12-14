import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError } from './api.ts';
import { NETWORK_TEXT } from './friends.ts';
import { presenceColor, presenceErrorText, selfPresence } from './presence.ts';

test('selfPresence', () => {
  assert.deepEqual(selfPresence({ type: 'presence.self', data: { chosen: 'online', effective: 'away' } }), { chosen: 'online', effective: 'away' });
  assert.equal(selfPresence({ type: 'presence.updated', data: { chosen: 'online', effective: 'away' } }), null);
  assert.equal(selfPresence({ type: 'presence.self', data: { chosen: 'busy', effective: 'away' } }), null);
  assert.equal(selfPresence({ type: 'presence.self' }), null);
});

test('presenceErrorText', () => {
  assert.equal(presenceErrorText(new ApiError(401, 'unauthenticated', [], null, false)), null);
  assert.equal(presenceErrorText(new NetworkError()), NETWORK_TEXT);
  assert.equal(presenceErrorText(new ApiError(500, 'internal', [], null, false)), 'Une erreur est survenue. Réessaie.');
});

test('presenceColor', () => {
  assert.equal(presenceColor('online'), 'var(--success)');
  assert.equal(presenceColor('away'), 'var(--warn)');
  assert.equal(presenceColor('dnd'), 'var(--danger)');
  assert.equal(presenceColor('offline'), 'var(--muted)');
  assert.equal(presenceColor(null), 'transparent');
});
