import { test } from 'node:test';
import assert from 'node:assert/strict';

// Node 24 n'a pas `URLPattern` en global : le test saute alors.
const has = typeof (globalThis as { URLPattern?: unknown }).URLPattern === 'function';

test('routes connues', { skip: !has }, async () => {
  const { match } = await import('./router.ts');
  assert.equal(match('http://x/register'), 'register');
  assert.equal(match('http://x/login'), 'login');
  assert.equal(match('http://x/verify-email?token=abc'), 'verify-email');
  assert.equal(match('http://x/'), 'home');
  assert.equal(match('http://x/forgot-password'), 'forgot-password');
  assert.equal(match('http://x/reset-password?token=t'), 'reset-password');
  assert.equal(match('http://x/change-password?token=t'), 'change-password');
  assert.equal(match('http://x/confirm-email?token=t'), 'confirm-email');
  assert.equal(match('http://x/settings'), 'settings');
  assert.equal(match('http://x/settings/exports'), 'settings');
  assert.equal(match('http://x/invite/abcDEF123456'), 'invite');
  assert.equal(match('http://x/inconnu'), 'not-found');
});
