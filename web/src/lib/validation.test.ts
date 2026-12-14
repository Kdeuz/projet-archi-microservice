import { test } from 'node:test';
import assert from 'node:assert/strict';
import { avatarSizeError, isEmail, length, passwordError, usernameError } from './validation.ts';

test('pseudo valide', () => {
  assert.equal(usernameError('lea.k'), null);
  assert.equal(usernameError('abc'), null);
  assert.equal(usernameError('a'.repeat(15)), null);
});

test('pseudo trop court, trop long ou hors jeu de caractères', () => {
  assert.notEqual(usernameError('ab'), null);
  assert.notEqual(usernameError('a'.repeat(16)), null);
  assert.equal(usernameError('A!'), 'Le pseudo compte entre 3 et 15 caractères.');
  assert.equal(usernameError('Lea.k'), 'Seuls a-z, 0-9, _ et . sont permis.');
  assert.equal(usernameError('lea k'), 'Seuls a-z, 0-9, _ et . sont permis.');
});

test('mot de passe : bornes 4 à 15', () => {
  assert.notEqual(passwordError('abc'), null);
  assert.equal(passwordError('abcd'), null);
  assert.equal(passwordError('a'.repeat(15)), null);
  assert.notEqual(passwordError('a'.repeat(16)), null);
});

test('mot de passe compté en caractères Unicode', () => {
  assert.equal(length('😀😀😀😀'), 4);
  assert.equal(passwordError('😀😀😀😀'), null);
  assert.notEqual(passwordError('😀😀😀'), null);
  assert.equal(passwordError('😀'.repeat(15)), null);
});

test('isEmail : présence de @', () => {
  assert.equal(isEmail('lea@x.fr'), true);
  assert.equal(isEmail('lea.k'), false);
});

test('avatar : limite à 2 097 152 octets', () => {
  assert.equal(avatarSizeError(2097152), null);
  assert.equal(avatarSizeError(2097153), 'L’image dépasse 2 Mo.');
});
