import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError, type ChannelRead, type ServerLayout } from './api.ts';
import {
  INVITE_AGES, INVITE_USES, applyChannelFrame, channelGroups, frameSpaceId, initial, inviteCode, inviteErrorText,
  inviteUrl, savePendingInvite, serverErrorText, takePendingInvite,
} from './server.ts';
import { NETWORK_TEXT } from './friends.ts';

const err = (status: number, code: string) => new ApiError(status, code, [], null, false);

test('listes de lien : valeurs et défauts du contrat', () => {
  assert.deepEqual(INVITE_AGES.map((a) => a.value), [1800, 3600, 21600, 43200, 86400, 604800, null]);
  assert.equal(INVITE_AGES.find((a) => a.default)?.value, 86400);
  assert.deepEqual(INVITE_USES.map((a) => a.value), [null, 1, 5, 10, 25, 50, 100]);
  assert.equal(INVITE_USES.find((a) => a.default)?.value, null);
});

test('inviteUrl', () => assert.equal(inviteUrl('https://x', 'abcDEF123456'), 'https://x/invite/abcDEF123456'));

test('inviteCode : 12 caractères alphanumériques seulement', () => {
  assert.equal(inviteCode('/invite/abcDEF123456'), 'abcDEF123456');
  assert.equal(inviteCode('/invite/abcDEF12345'), null);
  assert.equal(inviteCode('/invite/abcDEF1234567'), null);
  assert.equal(inviteCode('/invite/abcDEF12345!'), null);
  assert.equal(inviteCode('/invite/'), null);
  assert.equal(inviteCode('/other/abcDEF123456'), null);
});

const layout: ServerLayout = {
  space_id: 's',
  categories: [
    { category_id: 'c2', space_id: 's', name: 'B', position: 1 },
    { category_id: 'c1', space_id: 's', name: 'A', position: 0 },
  ],
  channels: [
    { conversation_id: 'k3', space_id: 's', name: 'z', category_id: 'c1', position: 1 },
    { conversation_id: 'k2', space_id: 's', name: 'y', category_id: 'c1', position: 0 },
    { conversation_id: 'k1', space_id: 's', name: 'g', category_id: null, position: 0 },
  ],
};

test('channelGroups : hors catégorie d’abord, puis catégories et salons par position', () => {
  const g = channelGroups(layout);
  assert.deepEqual(g.map((x) => x.category?.category_id ?? null), [null, 'c1', 'c2']);
  assert.deepEqual(g[1].channels.map((c) => c.conversation_id), ['k2', 'k3']);
  assert.deepEqual(g[2].channels, []);
});

test('channelGroups : groupe hors catégorie omis s’il est vide', () => {
  const g = channelGroups({ ...layout, channels: layout.channels.filter((c) => c.category_id) });
  assert.equal(g[0].category?.category_id, 'c1');
  assert.deepEqual(channelGroups({ space_id: 's', categories: [], channels: [] }), []);
});

test('applyChannelFrame : maximum, même tableau sans changement', () => {
  const reads: ChannelRead[] = [{ conversation_id: 'k1', seq: 5, last_read_seq: 5 }];
  const a = applyChannelFrame(reads, { type: 'message.created', data: { conversation_id: 'k1', seq: 6 } });
  assert.deepEqual(a, [{ conversation_id: 'k1', seq: 6, last_read_seq: 5 }]);
  assert.notEqual(a, reads);
  assert.equal(applyChannelFrame(a, { type: 'message.created', data: { conversation_id: 'k1', seq: 4 } }), a);
  const b = applyChannelFrame(a, { type: 'read_marker.updated', data: { conversation_id: 'k1', last_read_seq: 6 } });
  assert.equal(b[0].last_read_seq, 6);
  assert.equal(applyChannelFrame(b, { type: 'read_marker.updated', data: { conversation_id: 'k1', last_read_seq: 3 } }), b);
  assert.equal(applyChannelFrame(b, { type: 'message.created', data: { conversation_id: 'autre', seq: 9 } }), b);
  assert.equal(applyChannelFrame(b, { type: 'typing.started', data: { conversation_id: 'k1', seq: 9 } }), b);
});

test('frameSpaceId', () => {
  assert.equal(frameSpaceId({ space_id: 'a' }), 'a');
  assert.equal(frameSpaceId({ space: { space_id: 'b' } }), 'b');
  assert.equal(frameSpaceId({ member: { space_id: 'c' } }), 'c');
  assert.equal(frameSpaceId({}), undefined);
});

test('initial', () => {
  assert.equal(initial('projet'), 'P');
  assert.equal(initial('  émile'), 'É');
  assert.equal(initial(''), '?');
  assert.equal(initial(null), '?');
});

test('serverErrorText', () => {
  assert.equal(serverErrorText(err(422, 'validation_failed')), 'Le nom doit faire 1 à 100 caractères.');
  assert.equal(serverErrorText(err(409, 'server_limit_reached')), 'Tu es déjà dans 100 serveurs.');
  assert.equal(serverErrorText(err(409, 'space_full')), 'Ce serveur est complet.');
  assert.equal(serverErrorText(err(410, 'invite_expired')), "Ce lien a expiré ou n'est plus valide.");
  assert.equal(serverErrorText(err(404, 'not_found')), "Ce lien d'invitation n'existe pas.");
  assert.equal(serverErrorText(new NetworkError()), NETWORK_TEXT);
  assert.equal(serverErrorText(err(500, 'x')), 'Une erreur est survenue. Réessaie.');
});

test('inviteErrorText', () => {
  assert.equal(inviteErrorText(err(422, 'validation_failed')), 'Choix refusé. Réessaie.');
  assert.equal(inviteErrorText(err(404, 'not_found')), "Ce serveur n'existe plus.");
  assert.equal(inviteErrorText(new NetworkError()), NETWORK_TEXT);
});

test('code en attente : lu puis effacé', () => {
  const m = new Map<string, string>();
  const store = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
  assert.equal(takePendingInvite(store), null);
  savePendingInvite(store, 'abcDEF123456');
  assert.equal(takePendingInvite(store), 'abcDEF123456');
  assert.equal(takePendingInvite(store), null);
  store.setItem('racconnect.invite', 'mauvais');
  assert.equal(takePendingInvite(store), null);
  assert.equal(m.size, 0);
});
