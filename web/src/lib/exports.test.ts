import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ApiError, NetworkError, type AccountExport } from './api.ts';
import { deleteErrorText, exportErrorText, exportStatusText, formatDeadline, inProgress } from './exports.ts';

const ex = (status: AccountExport['status']): AccountExport => ({
  export_id: 'e', status, requested_at: '2026-12-14T17:05:00Z', deadline_at: '2026-12-17T17:05:00Z',
});
const api = (status: number, code: string, retry: number | null = null) => new ApiError(status, code, [], retry, false);

test('formatDeadline en français', () => {
  assert.equal(formatDeadline('2026-12-17T17:05:00Z', 'UTC').replace(/\s/g, ' '), '17 décembre 2026 à 17:05');
});

test('texte par état', () => {
  assert.equal(exportStatusText(ex('requested'), 'UTC').replace(/\s/g, ' '), 'En préparation. Prêt avant le 17 décembre 2026 à 17:05.');
  assert.match(exportStatusText(ex('assembling'), 'UTC'), /^En préparation/);
  assert.equal(exportStatusText(ex('failed')), 'Échec. Demande un nouvel export.');
  assert.equal(exportStatusText(ex('expired')), 'Expiré.');
});

test('inProgress', () => {
  assert.equal(inProgress([ex('ready'), ex('failed')]), false);
  assert.equal(inProgress([ex('ready'), ex('assembling')]), true);
  assert.equal(inProgress([ex('requested')]), true);
});

test('exportErrorText', () => {
  assert.equal(exportErrorText(new NetworkError()), 'Connexion impossible. Vérifie ton réseau et réessaie.');
  assert.equal(exportErrorText(api(401, 'unauthenticated')), null);
  assert.equal(exportErrorText(api(409, 'export_not_ready')), 'L’export n’est pas encore prêt.');
  assert.equal(exportErrorText(api(410, 'export_unavailable')), 'Cet export n’est plus disponible. Demande un nouvel export.');
  assert.equal(exportErrorText(api(500, 'x')), 'Une erreur est survenue. Réessaie.');
});

test('deleteErrorText', () => {
  assert.deepEqual(deleteErrorText(api(403, 'password_incorrect')), { field: true, text: 'Mot de passe incorrect.' });
  assert.deepEqual(deleteErrorText(api(429, 'rate_limited', 60)), { field: false, text: 'Trop d’essais. Réessaie dans 60 s.' });
  assert.equal(deleteErrorText(new NetworkError())?.field, false);
  assert.equal(deleteErrorText(api(401, 'unauthenticated')), null);
  assert.equal(deleteErrorText(api(500, 'x'))?.text, 'Une erreur est survenue. Réessaie.');
});

test('erreur inconnue : texte générique', () => {
  assert.equal(exportErrorText(new TypeError()), 'Une erreur est survenue. Réessaie.');
  assert.deepEqual(deleteErrorText(new TypeError()), { field: false, text: 'Une erreur est survenue. Réessaie.' });
});
